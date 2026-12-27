use std::path::Path;
use vision::{Device, PersonDetector, video::{ReadOpts, VideoReader, probe}};
fn main() -> anyhow::Result<()> {
    let video = Path::new("videos/sample_short.mp4");
    let mut r = VideoReader::open(video, &probe(video)?, ReadOpts { start_s: 5.0, max_frames: Some(1), ..Default::default() })?;
    let (_, f) = r.next_frame()?.unwrap();
    let mut d = PersonDetector::load(Path::new("models/yolox_m_humanart.onnx"), Device::Cpu)?;
    d.score_thr = 0.0;
    d.debug = true;
    let b = d.detect(&f)?;
    println!("{} boxes", b.len());
    for x in b.iter().take(8) { println!("{x:?}"); }
    Ok(())
}
