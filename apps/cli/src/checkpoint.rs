//! Mốc phân tích: kết quả nhận diện của từng đoạn video được ghi ra đĩa ngay khi xong đoạn, nên
//! tắt giữa chừng chỉ mất đoạn đang làm. Mốc gắn với đúng video + góc sân + cách phân tích
//! ([`Key`]); khác một thứ là bỏ hết, làm lại từ đầu.

use anyhow::{Context, Result, bail};
use court::Point2;
use serde::{Deserialize, Serialize};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use vision::{BBox, Keypoint};

/// Một người thấy trong khung hình (toạ độ pixel của video gốc).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Person {
    pub bbox: BBox,
    pub kps: [Keypoint; 17],
    /// Màu áo và màu quần/chân (BGR, 0..=1); `None` nếu không thấy rõ thân.
    pub look: Option<[f32; 6]>,
}

pub type People = Vec<Person>;

/// Một đoạn đã nhận diện xong. `end` = đoạn cuối của video.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Segment {
    pub frames: Vec<People>,
    pub end: bool,
}

/// Mọi thứ quyết định kết quả nhận diện. Đơn hay đôi không nằm ở đây vì chỉ ảnh hưởng bước sau.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Key {
    /// Tăng khi đổi cách nhận diện hoặc đổi dạng file mốc.
    pub version: u32,
    pub video_bytes: u64,
    pub video_hash: String,
    pub width: usize,
    pub height: usize,
    pub corners_px: [Point2; 4],
    pub start_s: f64,
    pub duration_s: Option<f64>,
    pub fps: f64,
    pub segment_frames: u64,
    pub detect_every: u64,
    pub models: Vec<u64>,
}

const MAGIC: &[u8; 4] = b"BMP1";
const PERSON_FLOATS: usize = 5 + 17 * 3 + 6;

/// Nhận dạng nội dung video mà không đọc hết file vài GB: 64 mẩu 64 KB rải đều + kích thước.
/// Không dùng đường dẫn hay ngày giờ: chép video sang chỗ khác vẫn chạy tiếp được, còn thay
/// video khác vào đúng tên cũ thì bị phát hiện.
pub fn video_hash(path: &Path) -> Result<(u64, String)> {
    const PART: u64 = 64 * 1024;
    let mut f = std::fs::File::open(path).with_context(|| format!("mở {}", path.display()))?;
    let len = f.metadata()?.len();
    let mut h = Fnv::default();
    let mut buf = Vec::with_capacity(PART as usize);
    for i in 0..64 {
        f.seek(SeekFrom::Start(len.saturating_sub(PART) / 63 * i))?;
        buf.clear();
        Read::by_ref(&mut f).take(PART).read_to_end(&mut buf)?;
        h.add(&buf);
    }
    Ok((len, format!("{:016x}", h.0)))
}

struct Fnv(u64);
impl Default for Fnv {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}
impl Fnv {
    fn add(&mut self, b: &[u8]) {
        for &x in b {
            self.0 = (self.0 ^ x as u64).wrapping_mul(0x100_0000_01b3);
        }
    }
}

/// Ghi ra file tạm rồi đổi tên: mất điện giữa chừng không để lại file dở.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension("tmp");
    let mut f = std::fs::File::create(&tmp).with_context(|| format!("ghi {}", tmp.display()))?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path).with_context(|| format!("ghi {}", path.display()))
}

pub struct Store {
    dir: PathBuf,
}

/// Thư mục mốc lúc mở ra trông thế nào.
#[derive(Debug, PartialEq, Eq)]
pub enum Opened {
    New,
    Same,
    /// Mốc cũ của video/góc sân/cách phân tích khác: đã xoá.
    Discarded,
}

impl Store {
    pub fn path(out: &Path) -> PathBuf {
        out.join("checkpoint")
    }

    pub fn open(out: &Path, key: &Key) -> Result<(Self, Opened)> {
        let dir = Self::path(out);
        let manifest = dir.join("key.json");
        let old = std::fs::read_to_string(&manifest).ok().map(|s| serde_json::from_str::<Key>(&s).ok());
        let state = match old {
            Some(Some(k)) if k == *key => Opened::Same,
            Some(_) => Opened::Discarded,
            None => Opened::New,
        };
        if state != Opened::Same {
            if dir.exists() {
                std::fs::remove_dir_all(&dir).context("xoá mốc cũ")?;
            }
            std::fs::create_dir_all(&dir)?;
            write_atomic(&manifest, serde_json::to_string_pretty(key)?.as_bytes())?;
        }
        Ok((Self { dir }, state))
    }

    /// Mở mốc của một kết quả đã có, để đọc lại (không cần biết trước [`Key`]).
    pub fn existing(out: &Path) -> Result<(Self, Key)> {
        let dir = Self::path(out);
        let s = std::fs::read_to_string(dir.join("key.json")).context("không còn dữ liệu nhận diện, cần phân tích lại")?;
        Ok((Self { dir }, serde_json::from_str(&s)?))
    }

    fn file(&self, i: u64) -> PathBuf {
        self.dir.join(format!("{i:05}.bin"))
    }

    pub fn save(&self, i: u64, seg: &Segment) -> Result<()> {
        write_atomic(&self.file(i), &encode(seg))
    }

    /// `None` nếu chưa có hoặc file hỏng (sẽ làm lại đoạn đó).
    pub fn load(&self, i: u64) -> Option<Segment> {
        decode(&std::fs::read(self.file(i)).ok()?).ok()
    }

    /// Bỏ đoạn cuối để lần sau nhận diện lại đoạn đó.
    pub fn forget_last(&self) {
        if let Some(i) = (0..).take_while(|&i| self.file(i).is_file()).last() {
            std::fs::remove_file(self.file(i)).ok();
        }
    }

    /// Đọc hết các đoạn theo thứ tự. Lỗi nếu chưa phân tích xong.
    pub fn load_all(&self) -> Result<Vec<People>> {
        let mut all = Vec::new();
        for i in 0.. {
            let s = self.load(i).with_context(|| format!("thiếu đoạn {i}: phân tích chưa xong"))?;
            all.extend(s.frames);
            if s.end {
                break;
            }
        }
        Ok(all)
    }
}

fn encode(seg: &Segment) -> Vec<u8> {
    let n: usize = seg.frames.iter().map(Vec::len).sum();
    let mut o = Vec::with_capacity(17 + seg.frames.len() + n * PERSON_FLOATS * 4);
    o.extend(MAGIC);
    o.push(seg.end as u8);
    o.extend((seg.frames.len() as u32).to_le_bytes());
    let put = |o: &mut Vec<u8>, v: f32| o.extend(v.to_le_bytes());
    for f in &seg.frames {
        o.push(f.len().min(255) as u8);
        for p in f.iter().take(255) {
            let b = &p.bbox;
            for v in [b.x1, b.y1, b.x2, b.y2, b.score] {
                put(&mut o, v);
            }
            for k in &p.kps {
                for v in [k.x, k.y, k.score] {
                    put(&mut o, v);
                }
            }
            for v in p.look.unwrap_or([f32::NAN; 6]) {
                put(&mut o, v);
            }
        }
    }
    let mut h = Fnv::default();
    h.add(&o);
    o.extend(h.0.to_le_bytes());
    o
}

fn decode(b: &[u8]) -> Result<Segment> {
    if b.len() < 17 || &b[..4] != MAGIC {
        bail!("không phải file mốc");
    }
    let (body, sum) = b.split_at(b.len() - 8);
    let mut h = Fnv::default();
    h.add(body);
    if h.0.to_le_bytes() != sum {
        bail!("file mốc hỏng");
    }
    let mut at = 9;
    let mut take = |n: usize| -> Result<&[u8]> {
        let s = body.get(at..at + n).context("file mốc cụt")?;
        at += n;
        Ok(s)
    };
    let n = u32::from_le_bytes(body[5..9].try_into().unwrap()) as usize;
    let mut frames = Vec::with_capacity(n);
    for _ in 0..n {
        let people = take(1)?[0] as usize;
        let mut f = Vec::with_capacity(people);
        for _ in 0..people {
            let raw = take(PERSON_FLOATS * 4)?;
            let v: Vec<f32> = raw.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
            f.push(Person {
                bbox: BBox { x1: v[0], y1: v[1], x2: v[2], y2: v[3], score: v[4] },
                kps: std::array::from_fn(|k| Keypoint { x: v[5 + k * 3], y: v[6 + k * 3], score: v[7 + k * 3] }),
                look: v[56].is_finite().then(|| v[56..62].try_into().unwrap()),
            });
        }
        frames.push(f);
    }
    Ok(Segment { frames, end: body[4] != 0 })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn person(x: f32, y: f32) -> Person {
        Person {
            bbox: BBox { x1: x - 20.0, y1: y - 100.0, x2: x + 20.0, y2: y, score: 0.9 },
            kps: [Keypoint { x, y: y - 3.0, score: 0.8 }; 17],
            look: None,
        }
    }

    pub fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("bm-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn key() -> Key {
        Key {
            version: 1,
            video_bytes: 10,
            video_hash: "a".into(),
            width: 960,
            height: 544,
            // Số lẻ: phải đọc lại đúng từng bit, nếu không mốc nào cũng bị coi là đã đổi góc.
            corners_px: [Point2::new(48.1, 1.0 / 3.0), Point2::new(947.7, 535.123456789), Point2::new(0.1 + 0.2, 344.0), Point2::new(357.0, 2f64.sqrt())],
            start_s: 0.0,
            duration_s: None,
            fps: 15.0,
            segment_frames: 300,
            detect_every: 2,
            models: vec![1, 2],
        }
    }

    #[test]
    fn segment_round_trip_and_corruption() {
        let mut p = person(100.25, 200.0 / 3.0);
        p.look = Some([0.1, 0.2, 0.3, 0.4, 0.5, 0.6]);
        let s = Segment { frames: vec![vec![p, person(5.0, 6.0)], vec![], vec![person(1.0, 2.0)]], end: true };
        let b = encode(&s);
        assert_eq!(decode(&b).unwrap(), s);
        assert!(decode(&b[..b.len() - 5]).is_err(), "file cụt phải bị từ chối");
        let mut bad = b.clone();
        bad[40] ^= 1;
        assert!(decode(&bad).is_err(), "sai một bit phải bị từ chối");
    }

    #[test]
    fn checkpoint_is_dropped_when_video_or_corners_change() {
        let d = temp("key");
        let k = key();
        let (st, o) = Store::open(&d, &k).unwrap();
        assert_eq!(o, Opened::New);
        st.save(0, &Segment { frames: vec![vec![]], end: true }).unwrap();
        let (st, o) = Store::open(&d, &k).unwrap();
        assert_eq!(o, Opened::Same);
        assert!(st.load(0).is_some());

        let mut moved = k.clone();
        moved.corners_px[2].x += 1.0;
        let (st, o) = Store::open(&d, &moved).unwrap();
        assert_eq!(o, Opened::Discarded);
        assert!(st.load(0).is_none(), "góc sân đổi: không được dùng lại mốc cũ");

        let other = Key { video_hash: "b".into(), ..moved.clone() };
        assert_eq!(Store::open(&d, &other).unwrap().1, Opened::Discarded);
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn video_hash_sees_content_not_name() {
        let d = temp("hash");
        let data: Vec<u8> = (0..3_000_000u32).map(|i| (i * 7 % 253) as u8).collect();
        std::fs::write(d.join("a.mp4"), &data).unwrap();
        std::fs::write(d.join("b.mp4"), &data).unwrap();
        let a = video_hash(&d.join("a.mp4")).unwrap();
        assert_eq!(a, video_hash(&d.join("b.mp4")).unwrap());
        let mut other = data;
        other.reverse();
        std::fs::write(d.join("a.mp4"), &other).unwrap();
        assert_ne!(a, video_hash(&d.join("a.mp4")).unwrap());
        std::fs::write(d.join("tiny"), b"x").unwrap();
        assert_eq!(video_hash(&d.join("tiny")).unwrap().0, 1);
        std::fs::remove_dir_all(d).ok();
    }
}
