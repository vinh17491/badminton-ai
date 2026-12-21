use std::path::Path;
use vision::{Device, PersonDetector, video::VideoReader};
fn main() -> anyhow::Result<()> {
    let mut r = VideoReader::open(Path::new("videos/sample_short.mp4"), 5.0, Some(0.1), None)?;
    let (_, f) = r.next_frame()?.unwrap();
    let mut d = PersonDetector::load(Path::new("models/yolox_m_humanart.onnx"), Device::Cpu)?;
    d.score_thr = 0.0;
    d.debug = true;
    let b = d.detect(&f)?;
    println!("{} boxes", b.len());
    for x in b.iter().take(8) { println!("{x:?}"); }
    Ok(())
}
