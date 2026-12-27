//! Đo thời gian từng khâu: giải mã, tìm người, tư thế.
//!   cargo run --release -p vision --features directml --example bench -- <video> <thư_mục_model> [cpu]
use std::time::Instant;
use vision::{Device, PersonDetector, PoseEstimator, video::{ReadOpts, VideoReader, probe}};

fn main() -> anyhow::Result<()> {
    let mut a = std::env::args().skip(1);
    let (video, models) = (a.next().unwrap(), std::path::PathBuf::from(a.next().unwrap()));
    let dev = if a.next().as_deref() == Some("cpu") { Device::Cpu } else { Device::DirectMl };
    let mut det = PersonDetector::load(&models.join("yolox_m_humanart.onnx"), dev)?;
    let mut pose = PoseEstimator::load(&models.join("rtmpose_m_body7_256x192.onnx"), dev, 4)?;
    let mut r = VideoReader::open(video.as_ref(), &probe(video.as_ref())?, ReadOpts { max_frames: Some(300), fps: Some(15.0), max_side: Some(1920), ..Default::default() })?;
    let (mut td, mut tl, mut tn, mut tp, mut n, mut np) = (0.0, 0.0, 0.0, 0.0, 0u32, 0u32);
    loop {
        let t = Instant::now();
        let Some((_, f)) = r.next_frame()? else { break };
        td += t.elapsed().as_secs_f64();
        let t = Instant::now();
        let lb = vision::Letterbox::new(&f);
        if n >= 5 { tl += t.elapsed().as_secs_f64(); }
        let t = Instant::now();
        let boxes = det.run(lb)?;
        if n >= 5 { tn += t.elapsed().as_secs_f64(); }
        let t = Instant::now();
        let few: Vec<_> = boxes.iter().take(4).map(|b| (&f, *b)).collect();
        pose.estimate(&few)?;
        np += if n >= 5 { few.len() as u32 } else { 0 };
        if n >= 5 { tp += t.elapsed().as_secs_f64(); }
        n += 1;
    }
    let m = (n - 5) as f64;
    println!("{n} khung · chờ giải mã {:.1} ms/khung · thu nhỏ {:.1} · tìm người {:.1} ms/khung · tư thế {:.1} ms/người", td * 1e3 / n as f64, tl * 1e3 / m, tn * 1e3 / m, tp * 1e3 / np as f64);
    Ok(())
}
