//! Phần nặng của phân tích: tìm người và tư thế trong từng khung hình, làm theo từng đoạn và
//! lưu mốc sau mỗi đoạn.
//!
//! Ba luồng nối nhau để GPU không phải chờ CPU: giải mã + thu nhỏ → tìm người → tư thế + ghi mốc.
//! Mỗi đoạn được đọc và nhận diện độc lập với đoạn trước, nên dừng rồi chạy tiếp cho đúng kết
//! quả như chạy liền một mạch.
//!
//! Tìm người là khâu tốn nhất nên chỉ chạy ở khung mốc (cách `detect_every` khung). Khung ở giữa
//! lấy khung người nội suy từ hai khung mốc kề nó; tư thế (thứ quyết định vị trí chân) vẫn chạy ở
//! MỌI khung. Có ai không nối được giữa hai khung mốc (chạy nhanh, mới xuất hiện, bị che) thì khung
//! giữa được tìm người đàng hoàng, không đoán.

use crate::checkpoint::{People, Person, Segment, Store};
use anyhow::{Result, anyhow};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use vision::frame::Frame;
use vision::{BBox, Keypoint, Letterbox, PersonDetector, PoseEstimator};

pub trait Finder: Send {
    fn find(&mut self, f: &Frame, ready: Option<Letterbox>) -> Result<Vec<BBox>>;
}
impl Finder for PersonDetector {
    fn find(&mut self, f: &Frame, ready: Option<Letterbox>) -> Result<Vec<BBox>> {
        self.run(ready.unwrap_or_else(|| Letterbox::new(f)))
    }
}

pub trait Poser {
    fn pose(&mut self, people: &[(&Frame, BBox)]) -> Result<Vec<[Keypoint; 17]>>;
}
impl Poser for PoseEstimator {
    fn pose(&mut self, people: &[(&Frame, BBox)]) -> Result<Vec<[Keypoint; 17]>> {
        self.estimate(people)
    }
}

/// Nguồn khung hình: mở đoạn thứ `i`, trả về các khung của đoạn và đó có phải đoạn cuối không
/// (nếu biết trước; đoạn ra thiếu khung cũng được hiểu là hết video).
pub trait Source: Sync {
    type Frames: Iterator<Item = Result<Frame>>;
    fn open(&self, i: u64) -> Result<Part<Self::Frames>>;
}
pub struct Part<F> {
    pub frames: F,
    pub want: u64,
    pub last: bool,
}

pub struct Plan {
    pub detect_every: u64,
    /// Pixel khung đọc ra / pixel video gốc.
    pub scale: f64,
}

enum Decoded {
    Frame(Frame, Option<Letterbox>),
    End { seg: u64, last: bool },
}
enum Found {
    Frames(Vec<(Frame, Vec<BBox>)>),
    End { seg: u64, last: bool },
}

/// Phần đã có mốc từ lần trước.
pub struct Resume {
    pub frames: Vec<People>,
    next: u64,
    pub finished: bool,
}

/// Đọc các đoạn liền nhau từ đầu đã xong. Đoạn hỏng hoặc thiếu ở giữa thì làm lại từ đó.
pub fn resume(store: &Store, segment_frames: u64) -> Resume {
    let mut r = Resume { frames: Vec::new(), next: 0, finished: false };
    while let Some(s) = store.load(r.next).filter(|s| s.end || s.frames.len() as u64 == segment_frames) {
        r.frames.extend(s.frames);
        r.next += 1;
        if s.end {
            r.finished = true;
            break;
        }
    }
    r
}

/// `near_court`: người có chân gần sân hay không (toạ độ pixel gốc); người khác bị bỏ trước khi
/// chạy tư thế. `report` nhận số khung đã xong, trả lỗi để dừng (mốc đã ghi
/// vẫn còn).
#[allow(clippy::too_many_arguments)]
pub fn run<S: Source>(
    plan: &Plan,
    source: &S,
    finder: &mut dyn Finder,
    poser: &mut dyn Poser,
    near_court: &(dyn Fn(&BBox) -> bool + Sync),
    store: &Store,
    had: Resume,
    report: &mut dyn FnMut(u64) -> Result<()>,
) -> Result<Vec<People>> {
    let Resume { mut frames, next: from, .. } = had;
    let scale = plan.scale;
    let to_source = move |b: &BBox| {
        let k = (1.0 / scale) as f32;
        BBox { x1: b.x1 * k, y1: b.y1 * k, x2: b.x2 * k, y2: b.y2 * k, score: b.score }
    };
    let keep = move |b: &BBox| near_court(&to_source(b));
    let every = plan.detect_every.max(1);

    std::thread::scope(|sc| {
        let (tx, decoded) = sync_channel::<Result<Decoded>>(8);
        sc.spawn(move || {
            if let Err(e) = decode(source, from, every, &tx) {
                let _ = tx.send(Err(e));
            }
        });
        let (tx, found) = sync_channel::<Result<Found>>(3);
        sc.spawn(move || {
            if let Err(e) = detect(decoded, finder, &keep, &tx) {
                let _ = tx.send(Err(e));
            }
        });

        let mut seg_frames: Vec<People> = Vec::new();
        for msg in found {
            match msg? {
                Found::Frames(batch) => {
                    let people: Vec<(&Frame, BBox)> = batch.iter().flat_map(|(f, bs)| bs.iter().map(move |b| (f, *b))).collect();
                    let mut poses = poser.pose(&people)?.into_iter();
                    for (f, bs) in &batch {
                        seg_frames.push(bs.iter().zip(&mut poses).map(|(b, k)| finish_person(f, b, k, scale)).collect());
                    }
                    report((frames.len() + seg_frames.len()) as u64)?;
                }
                Found::End { seg, last } => {
                    let s = Segment { frames: std::mem::take(&mut seg_frames), end: last };
                    store.save(seg, &s)?;
                    frames.extend(s.frames);
                    if last {
                        return Ok(frames);
                    }
                }
            }
        }
        Err(anyhow!("luồng đọc video dừng bất ngờ"))
    })
}

fn decode<S: Source>(source: &S, from: u64, every: u64, tx: &SyncSender<Result<Decoded>>) -> Result<()> {
    for seg in from.. {
        let part = source.open(seg)?;
        let mut n = 0;
        for f in part.frames {
            let f = f?;
            let ready = (n % every == 0 || n + 1 == part.want).then(|| Letterbox::new(&f));
            n += 1;
            if tx.send(Ok(Decoded::Frame(f, ready))).is_err() {
                return Ok(()); // bên nhận đã dừng
            }
        }
        let last = part.last || n < part.want;
        if tx.send(Ok(Decoded::End { seg, last })).is_err() || last {
            return Ok(());
        }
    }
    Ok(())
}

fn detect(
    rx: Receiver<Result<Decoded>>,
    finder: &mut dyn Finder,
    keep: &dyn Fn(&BBox) -> bool,
    tx: &SyncSender<Result<Found>>,
) -> Result<()> {
    let kept = |v: Vec<BBox>| v.into_iter().filter(|b| keep(b)).collect::<Vec<_>>();
    // Khung mốc trước (mọi người thấy được) và các khung đang chờ khung mốc sau.
    let mut prev: Vec<BBox> = Vec::new();
    let mut waiting: Vec<Frame> = Vec::new();
    for msg in rx {
        let out = match msg? {
            Decoded::Frame(f, None) => {
                waiting.push(f);
                continue;
            }
            Decoded::Frame(f, Some(lb)) => {
                let next = finder.find(&f, Some(lb))?;
                let gap = (waiting.len() + 1) as f32;
                let mut batch = Vec::with_capacity(waiting.len() + 1);
                for (i, w) in waiting.drain(..).enumerate() {
                    let boxes = match between(&prev, &next, keep, (i + 1) as f32 / gap) {
                        Some(b) => b,
                        None => finder.find(&w, None)?,
                    };
                    batch.push((w, kept(boxes)));
                }
                batch.push((f, kept(next.clone())));
                prev = next;
                Found::Frames(batch)
            }
            Decoded::End { seg, last } => {
                // Video hết trước khung mốc kế tiếp: tìm người ở từng khung còn lại.
                let mut batch = Vec::new();
                for w in waiting.drain(..) {
                    let b = finder.find(&w, None)?;
                    batch.push((w, kept(b)));
                }
                prev.clear();
                if !batch.is_empty() && tx.send(Ok(Found::Frames(batch))).is_err() {
                    return Ok(());
                }
                Found::End { seg, last }
            }
        };
        if tx.send(Ok(out)).is_err() {
            return Ok(());
        }
    }
    Ok(())
}

fn iou(a: &BBox, b: &BBox) -> f32 {
    let w = (a.x2.min(b.x2) - a.x1.max(b.x1)).max(0.0);
    let h = (a.y2.min(b.y2) - a.y1.max(b.y1)).max(0.0);
    let area = |r: &BBox| (r.x2 - r.x1).max(0.0) * (r.y2 - r.y1).max(0.0);
    let i = w * h;
    if i > 0.0 { i / (area(a) + area(b) - i) } else { 0.0 }
}

/// Khung người ở giữa hai khung mốc (`t` từ 0 tới 1). `None` nếu có người gần sân ở một bên mà
/// không tìm được đúng người đó ở bên kia.
fn between(a: &[BBox], b: &[BBox], keep: &dyn Fn(&BBox) -> bool, t: f32) -> Option<Vec<BBox>> {
    const SAME: f32 = 0.3;
    let mut pairs: Vec<(f32, usize, usize)> = Vec::new();
    for (i, p) in a.iter().enumerate() {
        for (j, q) in b.iter().enumerate() {
            let v = iou(p, q);
            if v >= SAME {
                pairs.push((v, i, j));
            }
        }
    }
    pairs.sort_by(|x, y| y.0.total_cmp(&x.0));
    let (mut ua, mut ub) = (vec![false; a.len()], vec![false; b.len()]);
    let mut out = Vec::new();
    for (_, i, j) in pairs {
        if ua[i] || ub[j] {
            continue;
        }
        (ua[i], ub[j]) = (true, true);
        let (p, q) = (&a[i], &b[j]);
        let m = |x: f32, y: f32| x + (y - x) * t;
        out.push(BBox { x1: m(p.x1, q.x1), y1: m(p.y1, q.y1), x2: m(p.x2, q.x2), y2: m(p.y2, q.y2), score: m(p.score, q.score) });
    }
    let lost = |v: &[BBox], used: &[bool]| v.iter().zip(used).any(|(x, u)| !u && keep(x));
    (!lost(a, &ua) && !lost(b, &ub)).then_some(out)
}

fn finish_person(f: &Frame, b: &BBox, kps: [Keypoint; 17], scale: f64) -> Person {
    let k = (1.0 / scale) as f32;
    Person {
        look: look(f, &kps),
        bbox: BBox { x1: b.x1 * k, y1: b.y1 * k, x2: b.x2 * k, y2: b.y2 * k, score: b.score },
        kps: kps.map(|p| Keypoint { x: p.x * k, y: p.y * k, score: p.score }),
    }
}

/// Màu áo (giữa thân) và màu quần/đùi, để phân biệt hai người cùng nửa sân khi đánh đôi.
fn look(f: &Frame, k: &[Keypoint; 17]) -> Option<[f32; 6]> {
    const THR: f32 = 0.4;
    let ok = |ids: &[usize]| ids.iter().all(|&i| k[i].score >= THR);
    if !ok(&[5, 6, 11, 12, 13, 14]) {
        return None;
    }
    let mix = |a: (f32, f32), b: (f32, f32), t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
    let p = |i: usize| (k[i].x, k[i].y);
    let mean = |pts: &[(f32, f32)]| -> Option<[f32; 3]> {
        let inside = |q: &&(f32, f32)| q.0 >= 0.0 && q.1 >= 0.0 && q.0 <= (f.width - 1) as f32 && q.1 <= (f.height - 1) as f32;
        let px: Vec<[f32; 3]> = pts.iter().filter(inside).map(|q| f.sample(q.0, q.1, [0; 3])).collect();
        (px.len() * 2 > pts.len()).then(|| std::array::from_fn(|c| px.iter().map(|v| v[c]).sum::<f32>() / px.len() as f32 / 255.0))
    };
    const STEPS: [f32; 5] = [0.2, 0.35, 0.5, 0.65, 0.8];
    let torso: Vec<_> = STEPS
        .iter()
        .flat_map(|&v| STEPS.map(|u| mix(mix(p(5), p(6), u), mix(p(11), p(12), u), v)))
        .collect();
    let legs: Vec<_> = [(11, 13), (12, 14)].iter().flat_map(|&(h, n)| [0.1, 0.2, 0.3, 0.4, 0.5].map(|t| mix(p(h), p(n), t))).collect();
    let (a, b) = (mean(&torso)?, mean(&legs)?);
    Some([a[0], a[1], a[2], b[0], b[1], b[2]])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checkpoint::Key;
    use crate::checkpoint::tests::temp;
    use court::Point2;
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

    fn bx(x: f32, y: f32) -> BBox {
        BBox { x1: x, y1: y, x2: x + 40.0, y2: y + 100.0, score: 0.9 }
    }

    #[test]
    fn middle_frame_is_interpolated_only_when_everyone_matches() {
        let all = |_: &BBox| true;
        let m = between(&[bx(0.0, 0.0), bx(200.0, 0.0)], &[bx(210.0, 0.0), bx(10.0, 4.0)], &all, 0.5).unwrap();
        assert!(m.contains(&bx(5.0, 2.0)) && m.contains(&bx(205.0, 0.0)), "{m:?}");
        assert!(between(&[bx(0.0, 0.0)], &[], &all, 0.5).is_none(), "người biến mất");
        assert!(between(&[bx(0.0, 0.0)], &[bx(39.0, 0.0)], &all, 0.5).is_none(), "di chuyển quá nhanh");
        // Khán giả lúc thấy lúc không thì không cần tìm lại.
        let left = |b: &BBox| b.x1 < 100.0;
        assert!(between(&[bx(0.0, 0.0), bx(500.0, 0.0)], &[bx(1.0, 0.0)], &left, 0.5).is_some());
    }

    /// Video giả: khung thứ n tô màu n; "model" giả suy ra người từ màu đó.
    struct Fake {
        total: u64,
        seg: u64,
        opened: AtomicU64,
    }
    impl Source for Fake {
        type Frames = Box<dyn Iterator<Item = Result<Frame>>>;
        fn open(&self, i: u64) -> Result<Part<Self::Frames>> {
            self.opened.fetch_add(1, Relaxed);
            let (a, b) = (i * self.seg, ((i + 1) * self.seg).min(self.total));
            Ok(Part { frames: Box::new((a..b.max(a)).map(|n| Ok(Frame::new(8, 8, [n as u8; 3])))), want: self.seg, last: false })
        }
    }
    struct Ai;
    impl Finder for Ai {
        fn find(&mut self, f: &Frame, _: Option<Letterbox>) -> Result<Vec<BBox>> {
            Ok(vec![bx(f.data[0] as f32, 0.0)])
        }
    }
    impl Poser for Ai {
        fn pose(&mut self, p: &[(&Frame, BBox)]) -> Result<Vec<[Keypoint; 17]>> {
            Ok(p.iter().map(|(f, b)| [Keypoint { x: b.x1, y: f.data[0] as f32, score: 0.1 }; 17]).collect())
        }
    }

    fn store(name: &str) -> (std::path::PathBuf, Store) {
        let d = temp(name);
        let k = Key {
            version: 1,
            video_bytes: 0,
            video_hash: String::new(),
            width: 8,
            height: 8,
            corners_px: [Point2::new(0.0, 0.0); 4],
            start_s: 0.0,
            duration_s: None,
            fps: 15.0,
            segment_frames: 10,
            detect_every: 2,
            models: vec![],
        };
        let s = Store::open(&d, &k).unwrap().0;
        (d, s)
    }

    #[test]
    fn stopped_run_continues_to_the_same_result() {
        let plan = Plan { detect_every: 2, scale: 0.5 };
        let near = |_: &BBox| true;
        let src = || Fake { total: 47, seg: 10, opened: AtomicU64::new(0) };
        let go = |src: &Fake, st: &Store, report: &mut dyn FnMut(u64) -> Result<()>| {
            run(&plan, src, &mut Ai, &mut Ai, &near, st, resume(st, 10), report)
        };
        let (d1, s1) = store("whole");
        let whole = go(&src(), &s1, &mut |_| Ok(())).unwrap();
        assert_eq!(whole.len(), 47);
        assert_eq!(whole[31][0].bbox.x1, 62.0, "toạ độ phải quy về pixel video gốc");

        // Dừng ở khung 25: hai đoạn đầu đã lưu, đoạn thứ ba mất.
        let (d2, s2) = store("half");
        let e = go(&src(), &s2, &mut |done| if done >= 25 { Err(anyhow!("dừng")) } else { Ok(()) });
        assert_eq!(e.err().unwrap().to_string(), "dừng");
        assert_eq!(resume(&s2, 10).frames.len(), 20);
        let b = src();
        let again = go(&b, &s2, &mut |_| Ok(())).unwrap();
        assert_eq!(b.opened.load(Relaxed), 3, "không đọc lại hai đoạn đã xong");
        assert!(again == whole);
        let r = resume(&s2, 10);
        assert!(r.finished && r.frames == whole, "đã xong hết thì không cần đọc video nữa");
        for d in [d1, d2] {
            std::fs::remove_dir_all(d).ok();
        }
    }

    #[test]
    fn read_error_is_not_end_of_video() {
        struct Broken;
        impl Source for Broken {
            type Frames = Box<dyn Iterator<Item = Result<Frame>>>;
            fn open(&self, _: u64) -> Result<Part<Self::Frames>> {
                let ok = (0..3).map(|_| Ok(Frame::new(8, 8, [1; 3])));
                Ok(Part { frames: Box::new(ok.chain([Err(anyhow!("rút ổ đĩa"))])), want: 10, last: false })
            }
        }
        let plan = Plan { detect_every: 2, scale: 1.0 };
        let (d, s) = store("broken");
        let e = run(&plan, &Broken, &mut Ai, &mut Ai, &|_: &BBox| true, &s, resume(&s, 10), &mut |_| Ok(()));
        assert_eq!(e.err().unwrap().to_string(), "rút ổ đĩa");
        assert!(s.load(0).is_none(), "đoạn dở không được lưu thành mốc");
        std::fs::remove_dir_all(d).ok();
    }
}
