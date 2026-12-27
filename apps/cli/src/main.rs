//! `badminton` — công cụ phân tích trận cầu lông sau khi quay (chạy trên PC/server).
//!
//!   badminton calibrate <video> [--at giây]          (mở cửa sổ bấm 4 góc sân → <video>.court.json)
//!   badminton analyze <video> --court <file.court.json> [tuỳ chọn]
//!   badminton frame <video> --at <giây> --out <file.png>
//!
//! Góc sân bấm theo thứ tự: gần-trái, gần-phải, xa-phải, xa-trái (4 góc sân ĐÔI).

mod calib;
mod calibrate;
mod checkpoint;
mod meter;
mod scan;
mod suggest;
mod tracks;

use anyhow::{Context, Result, bail};
use checkpoint::{Key, Opened, Store, video_hash, write_atomic};
use court::{Homography, Point2};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Instant;
use tracks::Tracks;
use vision::frame::Frame;
use vision::video::{ReadOpts, VideoInfo, VideoReader, VideoWriter, probe};
use vision::{Device, PersonDetector, PoseEstimator};

struct Args {
    video: PathBuf,
    corners: [Point2; 4],
    /// Kích thước ảnh lúc hiệu chỉnh (nếu từ file) — phải khớp video.
    court_size: Option<(usize, usize)>,
    per_side: usize,
    fps: Option<f64>,
    start: f64,
    duration: Option<f64>,
    out: PathBuf,
    models: PathBuf,
    device: Device,
    write_video: bool,
    detect_every: u64,
    segment_s: f64,
    fresh: bool,
}

fn usage() -> ! {
    eprintln!(
        "Cách dùng:
  badminton calibrate <video> [--at giây] [--out file.court.json] [--if-needed]
                    mở cửa sổ bấm 4 góc sân; mặc định lưu cạnh video: <tên>.court.json
                    (--if-needed: đã bấm cho đúng video này rồi thì không mở nữa)
  badminton analyze <video> (--court file.court.json | --corners \"x,y;...\") [--doubles] [--fps 30]
                    [--start giây] [--duration giây] [--out thư_mục] [--models thư_mục]
                    [--gpu] [--no-video] [--every 2] [--segment 20] [--fresh]
  badminton frame <video> --at <giây> --out <file.png>
  badminton suggest <thư_mục_kết_quả> [--n 12]
                    gợi ý ảnh đáng lưu từ kết quả analyze (cắt từ video gốc, vẽ thêm khung xương)

  --court    file hiệu chỉnh từ `badminton calibrate` (mặc định: <video>.court.json nếu có)
  --corners  hoặc nhập tay 4 góc sân ĐÔI (pixel), thứ tự: gần-trái; gần-phải; xa-phải; xa-trái
  --doubles  đánh đôi (mặc định đánh đơn)
  --fps      tần số khung dùng để phân tích (mặc định giữ nguyên video)
  --gpu      chạy model trên GPU (cần build với --features directml)
  --no-video không xuất overlay.mp4 (nhanh hơn, đỡ tốn ổ đĩa)
  --every    tìm người mỗi N khung, khung giữa nội suy (1 = mọi khung, chậm hơn)
  --segment  độ dài mỗi đoạn lưu mốc (giây)
  --fresh    bỏ mốc cũ, làm lại từ đầu

  Tắt giữa chừng thì chạy lại đúng lệnh cũ: phân tích chạy tiếp từ đoạn cuối đã lưu trong
  <thư_mục>/checkpoint. Đổi video, góc sân hoặc --fps thì mốc cũ bị bỏ."
    );
    std::process::exit(2)
}

fn parse_corners(s: &str) -> Result<[Point2; 4]> {
    let pts: Vec<Point2> = s
        .split(';')
        .map(|p| {
            let (x, y) = p.trim().split_once(',').context("mỗi góc phải có dạng x,y")?;
            Ok(Point2::new(x.trim().parse()?, y.trim().parse()?))
        })
        .collect::<Result<_>>()?;
    pts.try_into().map_err(|_| anyhow::anyhow!("cần đúng 4 góc"))
}

fn parse_analyze(mut it: impl Iterator<Item = String>) -> Result<Args> {
    let video = PathBuf::from(it.next().unwrap_or_else(|| usage()));
    let mut a = Args {
        video,
        corners: [Point2::new(0.0, 0.0); 4],
        court_size: None,
        per_side: 1,
        fps: None,
        start: 0.0,
        duration: None,
        out: PathBuf::from("out"),
        models: PathBuf::from("models"),
        device: Device::Cpu,
        write_video: true,
        detect_every: 2,
        segment_s: 20.0,
        fresh: false,
    };
    let mut have_corners = false;
    while let Some(k) = it.next() {
        let mut val = || it.next().with_context(|| format!("thiếu giá trị cho {k}"));
        match k.as_str() {
            "--corners" => {
                a.corners = parse_corners(&val()?)?;
                have_corners = true;
            }
            "--court" => {
                let f = calib::CourtFile::load(Path::new(&val()?))?;
                a.corners = f.corners_px;
                a.court_size = Some((f.image_width, f.image_height));
                have_corners = true;
            }
            "--doubles" => a.per_side = 2,
            "--fps" => a.fps = Some(val()?.parse()?),
            "--start" => a.start = val()?.parse()?,
            "--duration" => a.duration = Some(val()?.parse()?),
            "--out" => a.out = val()?.into(),
            "--models" => a.models = val()?.into(),
            "--gpu" => a.device = Device::DirectMl,
            "--no-video" => a.write_video = false,
            "--every" => a.detect_every = val()?.parse::<u64>()?.max(1),
            "--segment" => a.segment_s = val()?.parse::<f64>()?.max(1.0),
            "--fresh" => a.fresh = true,
            _ => bail!("tuỳ chọn lạ: {k}"),
        }
    }
    if !have_corners {
        let default = a.video.with_extension("court.json");
        if default.exists() {
            let f = calib::CourtFile::load(&default)?;
            a.corners = f.corners_px;
            a.court_size = Some((f.image_width, f.image_height));
            eprintln!("Dùng hiệu chỉnh {}", default.display());
        } else {
            bail!("chưa hiệu chỉnh sân — chạy trước: badminton calibrate \"{}\"", a.video.display());
        }
    }
    Ok(a)
}

fn main() -> Result<()> {
    let mut it = std::env::args().skip(1);
    match it.next().as_deref() {
        Some("analyze") => analyze(parse_analyze(it)?),
        Some("calibrate") => {
            let video = PathBuf::from(it.next().unwrap_or_else(|| usage()));
            let mut c = calibrate::CalibArgs { video, at: 0.0, out: None, corners: None, if_needed: false, snapshot: None };
            while let Some(k) = it.next() {
                let mut val = || it.next().with_context(|| format!("thiếu giá trị cho {k}"));
                match k.as_str() {
                    "--at" => c.at = val()?.parse()?,
                    "--out" => c.out = Some(val()?.into()),
                    "--if-needed" => c.if_needed = true,
                    "--corners" => c.corners = Some(parse_corners(&val()?)?),
                    "--snapshot" => c.snapshot = Some(val()?.into()),
                    _ => bail!("tuỳ chọn lạ: {k}"),
                }
            }
            calibrate::run(c)
        }
        Some("suggest") => {
            let dir = PathBuf::from(it.next().unwrap_or_else(|| usage()));
            let mut n = 12usize;
            while let Some(k) = it.next() {
                match k.as_str() {
                    "--n" => n = it.next().context("thiếu --n")?.parse()?,
                    _ => bail!("tuỳ chọn lạ: {k}"),
                }
            }
            suggest::run(&dir, n).map(|_| ())
        }
        Some("frame") => {
            let video = PathBuf::from(it.next().unwrap_or_else(|| usage()));
            let (mut at, mut out) = (0.0, PathBuf::from("frame.png"));
            while let Some(k) = it.next() {
                match k.as_str() {
                    "--at" => at = it.next().context("thiếu --at")?.parse()?,
                    "--out" => out = it.next().context("thiếu --out")?.into(),
                    _ => bail!("tuỳ chọn lạ: {k}"),
                }
            }
            let st = std::process::Command::new("ffmpeg")
                .args(["-v", "error", "-y", "-ss", &at.to_string(), "-i"])
                .arg(&video)
                .args(["-frames:v", "1"])
                .arg(&out)
                .status()?;
            if !st.success() {
                bail!("ffmpeg lỗi");
            }
            println!("đã lưu {}", out.display());
            Ok(())
        }
        _ => usage(),
    }
}

#[derive(Serialize)]
struct PlayerOut {
    id: usize,
    side: court::Side,
    report: movement::Report,
}

#[derive(Serialize)]
struct Output {
    video: String,
    info: VideoInfo,
    analysis_fps: f64,
    start_s: f64,
    frames: u64,
    /// Trong đó chừng này khung lấy lại từ lần chạy trước.
    resumed_frames: u64,
    mode: &'static str,
    corners_px: [Point2; 4],
    homography: Homography,
    model_inferences: u64,
    processing_s: f64,
    players: Vec<PlayerOut>,
    /// Số lần hai người cùng nửa sân [gần, xa] lẫn vào nhau mà không phân biệt được.
    uncertain_ids: [u32; 2],
    notes: Vec<String>,
}

/// Các đoạn của video, đọc độc lập với nhau.
struct VideoParts<'a> {
    path: &'a Path,
    info: &'a VideoInfo,
    start_s: f64,
    fps: f64,
    segment_frames: u64,
    /// Tổng số khung cần lấy khi người dùng giới hạn --duration.
    limit: Option<u64>,
}

struct Frames(VideoReader);
impl Iterator for Frames {
    type Item = Result<Frame>;
    fn next(&mut self) -> Option<Self::Item> {
        self.0.next_frame().map(|f| f.map(|f| f.1)).transpose()
    }
}

/// Khung hình lớn hơn mức này được thu nhỏ lúc giải mã: model chỉ nhìn ảnh 640 px và vùng người
/// 192×256 px, đẩy khung 4K qua ống dẫn chỉ tốn thời gian.
const MAX_SIDE: usize = 1920;

impl scan::Source for VideoParts<'_> {
    type Frames = Frames;
    fn open(&self, i: u64) -> Result<scan::Part<Frames>> {
        let first = i * self.segment_frames;
        let want = self.limit.map_or(self.segment_frames, |n| self.segment_frames.min(n - first));
        let opts = ReadOpts { max_frames: Some(want), fps: Some(self.fps), max_side: Some(MAX_SIDE), ..from_frame(self.start_s, self.fps, first) };
        let next = first + want;
        // Còn chưa tới nửa khung thì không mở thêm đoạn nào nữa.
        let past_end = self.info.duration_s > 0.0 && self.start_s + (next as f64 + 0.5) / self.fps >= self.info.duration_s;
        Ok(scan::Part {
            frames: Frames(VideoReader::open(self.path, self.info, opts)?),
            want,
            last: past_end || self.limit.is_some_and(|n| next >= n),
        })
    }
}

/// Đọc từ khung thứ `n` của lần phân tích. Tua tới sớm hơn hai khung rồi bỏ đi, để khung đầu
/// đoạn được chọn giống hệt như khi đọc liền từ đầu video.
fn from_frame(start_s: f64, fps: f64, n: u64) -> ReadOpts {
    let skip = n.min(2);
    ReadOpts { start_s: start_s + (n - skip) as f64 / fps, skip, ..Default::default() }
}

/// Người có chân trong hoặc sát sân. Khán giả, trọng tài ở xa bị bỏ trước khi chạy tư thế.
fn near_court(h: &Homography, b: &vision::BBox) -> bool {
    let (x, y) = b.bottom_center();
    h.apply(Point2::new(x as f64, y as f64)).is_some_and(|p| court::in_doubles_area(p, 1.5))
}

fn mmss(s: f64) -> String {
    format!("{:02}:{:02}", s as u64 / 60, s as u64 % 60)
}

fn analyze(a: Args) -> Result<()> {
    let h = Homography::from_doubles_corners(a.corners).context("hiệu chỉnh sân thất bại")?;
    let hinv = h.inverse().context("homography không khả nghịch")?;
    let info = probe(&a.video)?;
    if let Some((w, h)) = a.court_size {
        if (w, h) != (info.width, info.height) {
            bail!(
                "file hiệu chỉnh làm trên ảnh {w}x{h} nhưng video là {}x{} — hãy chạy lại badminton calibrate cho video này",
                info.width,
                info.height
            );
        }
    }
    if info.duration_s > 0.0 && a.start >= info.duration_s {
        bail!("--start {} vượt quá độ dài video ({:.1} giây)", a.start, info.duration_s);
    }
    std::fs::create_dir_all(&a.out)?;
    let t0 = Instant::now();

    let fps = a.fps.filter(|f| *f > 0.0).map_or(info.fps, |f| f.min(info.fps));
    let segment_frames = ((a.segment_s * fps).round() as u64).max(a.detect_every);
    let model_files = [a.models.join("yolox_m_humanart.onnx"), a.models.join("rtmpose_m_body7_256x192.onnx")];
    let models = model_files
        .iter()
        .map(|p| Ok(std::fs::metadata(p).with_context(|| format!("thiếu model {}", p.display()))?.len()))
        .collect::<Result<Vec<u64>>>()?;
    let (video_bytes, hash) = video_hash(&a.video)?;
    let key = Key {
        version: 1,
        video_bytes,
        video_hash: hash,
        width: info.width,
        height: info.height,
        corners_px: a.corners,
        start_s: a.start,
        duration_s: a.duration,
        fps,
        segment_frames,
        detect_every: a.detect_every,
        models,
    };
    if a.fresh {
        std::fs::remove_dir_all(Store::path(&a.out)).ok();
    }
    let (store, opened) = Store::open(&a.out, &key)?;
    if opened == Opened::Discarded {
        eprintln!("Video, góc sân hoặc cách phân tích đã đổi: bỏ mốc cũ, làm lại từ đầu.");
        clear_results(&a.out);
    }
    let had = scan::resume(&store, segment_frames);
    let resumed = had.frames.len() as u64;
    if resumed > 0 {
        eprintln!("Chạy tiếp từ {} (đã xong {resumed} khung ở lần trước).", mmss(a.start + resumed as f64 / fps));
    }

    let limit = a.duration.map(|d| ((d * fps).round() as u64).max(1));
    let known = (info.duration_s > 0.0).then(|| ((info.duration_s - a.start) * fps).round() as u64);
    let total = match (limit, known) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    let frames = if had.finished {
        had.frames
    } else {
        let parts = VideoParts { path: &a.video, info: &info, start_s: a.start, fps, segment_frames, limit };
        // Model chỉ được nạp khi thật sự còn đoạn phải nhận diện.
        let mut finder = PersonDetector::load(&model_files[0], a.device)?;
        let mut poser = PoseEstimator::load(&model_files[1], a.device, 4)?;
        let scale = VideoReader::scale_for(&info, Some(MAX_SIDE));
        let plan = scan::Plan { detect_every: a.detect_every, scale };
        let mut meter = meter::Meter::new(resumed, total);
        let frames = scan::run(&plan, &parts, &mut finder, &mut poser, &|b| near_court(&h, b), &store, had, &mut |n| meter.tick(n))?;
        meter.finish(frames.len() as u64)?;
        frames
    };
    if frames.is_empty() {
        bail!("không đọc được khung hình nào từ video");
    }

    let tracks = tracks::follow(&frames, &h, a.per_side, a.start, fps);
    let mut notes = vec![
        "Vị trí = điểm chân (mắt cá) chiếu xuống mặt sân bằng homography 4 góc.".to_string(),
        "Chỉ số chỉ được công bố khi đo được ≥ 60% thời gian; nếu không, status = insufficient.".into(),
        "Mỗi người gắn với một nửa sân: nếu hai bên đổi sân giữa video thì số liệu là của nửa sân đó, không phải của một người.".into(),
    ];
    // Hình ngừng sớm hơn hẳn thời lượng ghi trong file: video hỏng hoặc chép dở.
    let end_s = tracks.time(frames.len());
    let should = info.video_s.map(|v| limit.map_or(v, |n| v.min(a.start + n as f64 / fps)));
    if let Some(v) = should.filter(|v| end_s + 2.0 < *v) {
        notes.push(format!("Video chỉ đọc được tới {} trên {}: phần sau bị hỏng hoặc chép chưa đủ.", mmss(end_s), mmss(v)));
        eprintln!("{}", notes.last().unwrap());
        // Có thể do ổ đĩa rút ra giữa chừng: lần sau đọc lại đoạn cuối.
        store.forget_last();
    }
    write_tracks(&a.out.join("tracks.csv"), &tracks)?;
    if a.write_video {
        write_overlay(&a, &info, &hinv, &tracks, &frames)?;
    } else {
        std::fs::remove_file(a.out.join("overlay.mp4")).ok();
    }

    let players = tracks.slots.iter().zip(tracks.reports()).map(|(s, report)| PlayerOut { id: s.id, side: s.side, report }).collect();
    let out = Output {
        video: std::path::absolute(&a.video)?.display().to_string(),
        analysis_fps: fps,
        start_s: a.start,
        frames: frames.len() as u64,
        resumed_frames: resumed,
        mode: if a.per_side == 2 { "doubles" } else { "singles" },
        corners_px: a.corners,
        homography: h,
        model_inferences: vision::INFERENCE_COUNT.load(std::sync::atomic::Ordering::Relaxed),
        processing_s: t0.elapsed().as_secs_f64(),
        players,
        uncertain_ids: tracks.uncertain_ids,
        notes,
        info,
    };
    let path = a.out.join("movement.json");
    write_atomic(&path, serde_json::to_string_pretty(&out)?.as_bytes())?;
    print_summary(&out, &path);
    Ok(())
}

/// Xoá kết quả của video/góc sân cũ, để không ai thấy ảnh hay số liệu của trận khác.
fn clear_results(dir: &Path) {
    for f in ["movement.json", "tracks.csv", "overlay.mp4", "suggestions.json"] {
        std::fs::remove_file(dir.join(f)).ok();
    }
    std::fs::remove_dir_all(dir.join("suggestions")).ok();
}

fn write_tracks(path: &Path, t: &Tracks) -> Result<()> {
    use std::fmt::Write;
    let mut s = String::from("t,player,court_x,court_y,confidence,img_x,img_y\n");
    for (i, at) in t.at.iter().enumerate() {
        for (n, f) in at.iter().enumerate() {
            if let Some((_, f)) = f {
                writeln!(s, "{:.4},{},{:.3},{:.3},{:.3},{:.1},{:.1}", t.time(i), n + 1, f.court.x, f.court.y, f.confidence, f.img.0, f.img.1)?;
            }
        }
    }
    write_atomic(path, s.as_bytes())
}

/// Lượt đọc video thứ hai, không dùng AI: vẽ kết quả lên từng khung.
fn write_overlay(a: &Args, info: &VideoInfo, hinv: &Homography, t: &Tracks, frames: &[checkpoint::People]) -> Result<()> {
    let opts = ReadOpts { start_s: a.start, fps: Some(t.fps), max_frames: Some(frames.len() as u64), ..Default::default() };
    let mut r = VideoReader::open(&a.video, info, opts)?;
    let mut w = VideoWriter::create(&a.out.join("overlay.mp4"), info.width, info.height, t.fps)?;
    eprintln!("Đang ghi overlay.mp4…");
    for (i, people) in frames.iter().enumerate() {
        let Some((_, mut f)) = r.next_frame()? else { break };
        t.draw(&mut f, hinv, people, i);
        w.write(&f)?;
    }
    w.finish()
}

fn print_summary(o: &Output, path: &Path) {
    let new = o.frames - o.resumed_frames;
    println!("Xử lý {new} khung trong {:.1}s ({:.1} khung/s).", o.processing_s, new as f64 / o.processing_s);
    for p in &o.players {
        match &p.report {
            movement::Report::Measured { metrics: m, quality: q } => println!(
                "  Người {} ({:?}): {:.1} m · TB {:.2} m/s · max {:.2} m/s · đo được {:.0}% thời gian",
                p.id,
                p.side,
                m.distance_m,
                m.avg_speed_mps,
                m.max_speed_mps,
                q.measured_fraction * 100.0
            ),
            movement::Report::Insufficient { reason, .. } => {
                println!("  Người {} ({:?}): KHÔNG ĐỦ DỮ LIỆU — {reason}", p.id, p.side)
            }
        }
    }
    println!("Kết quả: {}", path.display());
}
