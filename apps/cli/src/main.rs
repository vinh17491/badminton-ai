//! `badminton` — công cụ phân tích trận cầu lông sau khi quay (chạy trên PC/server).
//!
//!   badminton calibrate <video> [--at giây]          (mở cửa sổ bấm 4 góc sân → <video>.court.json)
//!   badminton analyze <video> --court <file.court.json> [tuỳ chọn]
//!   badminton frame <video> --at <giây> --out <file.png>
//!
//! Góc sân bấm theo thứ tự: gần-trái, gần-phải, xa-phải, xa-trái (4 góc sân ĐÔI).

mod calib;
mod calibrate;
mod suggest;

use anyhow::{Context, Result, bail};
use court::{Homography, Point2, court_lines, dims};
use movement::Sample;
use serde::Serialize;
use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;
use vision::frame::{Bgr, Frame};
use vision::video::{VideoReader, VideoWriter, probe};
use vision::{BBox, Device, Keypoint, L_ANKLE, PersonDetector, PoseEstimator, R_ANKLE, SKELETON};

const COLORS: [Bgr; 4] = [[0, 165, 255], [255, 140, 0], [80, 220, 80], [220, 60, 220]];
const LINE: Bgr = [0, 255, 255];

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
}

fn usage() -> ! {
    eprintln!(
        "Cách dùng:
  badminton calibrate <video> [--at giây] [--out file.court.json]
                    mở cửa sổ bấm 4 góc sân; mặc định lưu cạnh video: <tên>.court.json
  badminton analyze <video> (--court file.court.json | --corners \"x,y;...\") [--doubles] [--fps 30]
                    [--start giây] [--duration giây] [--out thư_mục] [--models thư_mục]
                    [--gpu] [--no-video]
  badminton frame <video> --at <giây> --out <file.png>
  badminton suggest <thư_mục_kết_quả> [--n 12]
                    gợi ý ảnh đáng lưu từ kết quả analyze (cắt JPEG từ overlay.mp4)

  --court    file hiệu chỉnh từ `badminton calibrate` (mặc định: <video>.court.json nếu có)
  --corners  hoặc nhập tay 4 góc sân ĐÔI (pixel), thứ tự: gần-trái; gần-phải; xa-phải; xa-trái
  --doubles  đánh đôi (mặc định đánh đơn)
  --fps      tần số khung dùng để phân tích (mặc định giữ nguyên video)
  --gpu      chạy model trên GPU (cần build với --features directml)"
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
            let mut c = calibrate::CalibArgs { video, at: 0.0, out: None, corners: None, snapshot: None };
            while let Some(k) = it.next() {
                let mut val = || it.next().with_context(|| format!("thiếu giá trị cho {k}"));
                match k.as_str() {
                    "--at" => c.at = val()?.parse()?,
                    "--out" => c.out = Some(val()?.into()),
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

/// Điểm chân: trung điểm hai mắt cá nếu pose đủ tin cậy, nếu không thì đáy giữa khung người.
fn foot_point(b: &BBox, kps: Option<&[Keypoint; 17]>) -> ((f64, f64), f32) {
    const THR: f32 = 0.3;
    if let Some(k) = kps {
        let (l, r) = (k[L_ANKLE], k[R_ANKLE]);
        let pts: Vec<&Keypoint> = [&l, &r].into_iter().filter(|p| p.score >= THR).collect();
        if !pts.is_empty() {
            let n = pts.len() as f64;
            let x = pts.iter().map(|p| p.x as f64).sum::<f64>() / n;
            let y = pts.iter().map(|p| p.y as f64).sum::<f64>() / n;
            // Mắt cá cao hơn mặt sân vài cm; dịch xuống một chút theo chiều cao khung người.
            let y = y + 0.03 * (b.y2 - b.y1) as f64;
            return ((x, y), b.score * if pts.len() == 2 { 1.0 } else { 0.85 });
        }
    }
    let (x, y) = b.bottom_center();
    ((x as f64, y as f64), b.score * 0.7)
}

#[derive(Serialize)]
struct PlayerOut {
    id: usize,
    side: court::Side,
    report: movement::Report,
}

#[derive(Serialize)]
struct Output<'a> {
    video: String,
    info: &'a vision::video::VideoInfo,
    analysis_fps: f64,
    start_s: f64,
    frames: u64,
    mode: &'static str,
    corners_px: [Point2; 4],
    homography: Homography,
    model_inferences: u64,
    processing_s: f64,
    players: Vec<PlayerOut>,
    notes: Vec<&'static str>,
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
    std::fs::create_dir_all(&a.out)?;

    let det_path = a.models.join("yolox_m_humanart.onnx");
    let pose_path = a.models.join("rtmpose_m_body7_256x192.onnx");
    let mut det = PersonDetector::load(&det_path, a.device)?;
    let mut pose = PoseEstimator::load(&pose_path, a.device)?;
    let mut reader = VideoReader::open(&a.video, a.start, a.duration, a.fps)?;
    let fps = reader.out_fps;
    let mut writer = if a.write_video {
        Some(VideoWriter::create(&a.out.join("overlay.mp4"), info.width, info.height, fps)?)
    } else {
        None
    };
    let mut csv = std::io::BufWriter::new(std::fs::File::create(a.out.join("tracks.csv"))?);
    writeln!(csv, "t,player,court_x,court_y,confidence,img_x,img_y")?;

    let mut tracker = tracking::Tracker::new(tracking::Config { players_per_side: a.per_side, ..Default::default() });
    let mut samples: Vec<Vec<Sample>> = Vec::new();
    let mut trails: Vec<VecDeque<Point2>> = Vec::new();
    let t0 = Instant::now();
    let mut frames = 0u64;
    let expected = a.duration.unwrap_or(info.duration_s - a.start).max(0.0) * fps;

    while let Some((t, mut frame)) = reader.next_frame()? {
        let boxes = det.detect(&frame)?;
        // Chỉ chạy pose cho người có chân nằm trong/gần sân (bỏ khán giả, trọng tài).
        let mut cands: Vec<(BBox, [Keypoint; 17], (f64, f64), f32, Point2)> = Vec::new();
        for b in boxes {
            let (bx, by) = b.bottom_center();
            let Some(rough) = h.apply(Point2::new(bx as f64, by as f64)) else { continue };
            if !court::in_doubles_area(rough, 1.5) {
                continue;
            }
            let kps = pose.estimate(&frame, &b)?;
            let (img_pt, conf) = foot_point(&b, Some(&kps));
            let Some(cp) = h.apply(Point2::new(img_pt.0, img_pt.1)) else { continue };
            cands.push((b, kps, img_pt, conf, cp));
        }
        let dets: Vec<tracking::Detection> =
            cands.iter().map(|c| tracking::Detection { foot: c.4, score: c.3 }).collect();
        let assigned = tracker.update(t, &dets);
        while samples.len() < tracker.slots.len() {
            samples.push(Vec::new());
            trails.push(VecDeque::new());
        }
        for (s, a_) in assigned.iter().enumerate() {
            match a_ {
                Some(d) => {
                    let c = &cands[*d];
                    samples[s].push(Sample { t, pos: Some(c.4), confidence: c.3 });
                    writeln!(csv, "{t:.4},{},{:.3},{:.3},{:.3},{:.1},{:.1}", s + 1, c.4.x, c.4.y, c.3, c.2.0, c.2.1)?;
                    trails[s].push_back(c.4);
                }
                None => samples[s].push(Sample { t, pos: None, confidence: 0.0 }),
            }
            while trails[s].len() > (fps * 2.0) as usize {
                trails[s].pop_front();
            }
        }

        if let Some(w) = writer.as_mut() {
            draw_overlay(&mut frame, &hinv, &cands, &assigned, &trails);
            w.write(&frame)?;
        }
        frames += 1;
        if frames % 50 == 0 {
            let el = t0.elapsed().as_secs_f64();
            eprint!(
                "\r  {frames}/{expected:.0} khung · {:.1} khung/s · còn ~{:.0}s   ",
                frames as f64 / el,
                (expected - frames as f64).max(0.0) / (frames as f64 / el)
            );
        }
    }
    eprintln!();
    if let Some(w) = writer {
        w.finish()?;
    }
    csv.flush()?;

    let cfg = movement::Config::default();
    let players: Vec<PlayerOut> = tracker
        .slots
        .iter()
        .zip(&samples)
        .map(|(s, smp)| PlayerOut { id: s.id, side: s.side, report: movement::analyze(smp, &cfg) })
        .collect();
    let out = Output {
        video: a.video.display().to_string(),
        info: &info,
        analysis_fps: fps,
        start_s: a.start,
        frames,
        mode: if a.per_side == 2 { "doubles" } else { "singles" },
        corners_px: a.corners,
        homography: h,
        model_inferences: vision::INFERENCE_COUNT.load(std::sync::atomic::Ordering::Relaxed),
        processing_s: t0.elapsed().as_secs_f64(),
        players,
        notes: vec![
            "Vị trí = điểm chân (mắt cá) chiếu xuống mặt sân bằng homography 4 góc.",
            "Chỉ số chỉ được công bố khi đo được ≥ 60% thời gian; nếu không, status = insufficient.",
            "Đánh đôi: hai người cùng nửa sân có thể bị đổi ID khi đi sát nhau.",
        ],
    };
    let path = a.out.join("movement.json");
    std::fs::write(&path, serde_json::to_string_pretty(&out)?)?;
    print_summary(&out, &path);
    Ok(())
}

fn print_summary(o: &Output, path: &Path) {
    println!(
        "Xử lý {} khung trong {:.1}s ({:.1} khung/s).",
        o.frames,
        o.processing_s,
        o.frames as f64 / o.processing_s
    );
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

fn draw_overlay(
    f: &mut Frame,
    hinv: &Homography,
    cands: &[(BBox, [Keypoint; 17], (f64, f64), f32, Point2)],
    assigned: &[Option<usize>],
    trails: &[VecDeque<Point2>],
) {
    // Vạch sân chiếu ngược lên ảnh — để kiểm tra hiệu chỉnh có khớp không.
    for (p, q) in court_lines() {
        if let (Some(a), Some(b)) = (hinv.apply(p), hinv.apply(q)) {
            f.line(a.x, a.y, b.x, b.y, LINE, 1);
        }
    }
    // Người không được ghép (ví dụ vượt giới hạn) vẽ xám.
    let owner = |d: usize| assigned.iter().position(|a| *a == Some(d));
    for (d, c) in cands.iter().enumerate() {
        let col = owner(d).map(|s| COLORS[s % 4]).unwrap_or([150, 150, 150]);
        let b = &c.0;
        f.rect(b.x1 as f64, b.y1 as f64, b.x2 as f64, b.y2 as f64, col, 2);
        for (i, j) in SKELETON {
            let (p, q) = (c.1[i], c.1[j]);
            if p.score > 0.3 && q.score > 0.3 {
                f.line(p.x as f64, p.y as f64, q.x as f64, q.y as f64, col, 1);
            }
        }
        f.disc(c.2.0, c.2.1, 4.0, [0, 0, 255]);
    }
    // Minimap nhìn từ trên xuống ở góc phải trên. Nửa xa ở trên, nửa gần ở dưới.
    let ppm = 13.0;
    let (mw, mh) = ((dims::DOUBLES_WIDTH * ppm) as usize + 16, (dims::LENGTH * ppm) as usize + 16);
    let (ox, oy) = (f.width.saturating_sub(mw + 8), 8usize);
    f.darken(ox, oy, mw, mh, 0.35);
    let map = |p: Point2| (ox as f64 + 8.0 + p.x * ppm, oy as f64 + 8.0 + (dims::LENGTH - p.y) * ppm);
    for (p, q) in court_lines() {
        let (a, b) = (map(p), map(q));
        f.line(a.0, a.1, b.0, b.1, [230, 230, 230], 1);
    }
    for (s, tr) in trails.iter().enumerate() {
        let col = COLORS[s % 4];
        let n = tr.len();
        for (i, p) in tr.iter().enumerate() {
            let (x, y) = map(*p);
            let r = if i + 1 == n { 4.0 } else { 1.0 };
            f.disc(x, y, r, col);
        }
    }
}
