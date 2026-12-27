//! Đọc/ghi video qua tiến trình ffmpeg (ffmpeg dùng bộ giải mã phần cứng nếu có).
//! Video không bao giờ bị nạp toàn bộ vào RAM: đọc từng khung một.

use crate::frame::Frame;
use anyhow::{Context, Result, bail};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

#[derive(Debug, Clone, serde::Serialize)]
pub struct VideoInfo {
    /// Kích thước khung SAU KHI xoay (điện thoại quay dọc lưu khung ngang kèm góc xoay, và ffmpeg
    /// tự xoay lúc giải mã).
    pub width: usize,
    pub height: usize,
    pub fps: f64,
    /// 0 nếu file không ghi thời lượng.
    pub duration_s: f64,
    /// Thời lượng riêng của luồng hình, nếu file có ghi (tiếng có thể dài hơn hình).
    #[serde(skip)]
    pub video_s: Option<f64>,
}

pub fn probe(path: &Path) -> Result<VideoInfo> {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries"])
        .arg("stream=width,height,r_frame_rate,avg_frame_rate,duration:stream_tags=rotate:stream_side_data=rotation:format=duration")
        .args(["-of", "json"])
        .arg(path)
        .output()
        .context("không chạy được ffprobe — hãy cài ffmpeg và thêm vào PATH")?;
    if !out.status.success() {
        bail!("ffprobe lỗi: {}", String::from_utf8_lossy(&out.stderr));
    }
    parse_probe(&String::from_utf8_lossy(&out.stdout))
}

fn parse_probe(json: &str) -> Result<VideoInfo> {
    let v: serde_json::Value = serde_json::from_str(json).context("ffprobe trả về dữ liệu lạ")?;
    let s = &v["streams"][0];
    let num = |x: &serde_json::Value| x.as_f64().or_else(|| x.as_str()?.parse().ok());
    let rate = |k: &str| {
        let (a, b) = s[k].as_str()?.split_once('/')?;
        let r = a.parse::<f64>().ok()? / b.parse::<f64>().ok()?;
        (r.is_finite() && r > 0.0).then_some(r)
    };
    let side = |k: &str| s[k].as_u64().filter(|&n| n > 0).with_context(|| format!("file không có hình (thiếu {k})"));
    let (w, h) = (side("width")? as usize, side("height")? as usize);
    // r_frame_rate là "nhịp nhỏ nhất" của file: video tốc độ thay đổi có thể ghi 600 hay 90000.
    // Khi lệch nhiều so với tốc độ trung bình thì tin tốc độ trung bình.
    let fps = match (rate("r_frame_rate"), rate("avg_frame_rate")) {
        (Some(r), Some(a)) if (r / a - 1.0).abs() > 0.1 => a,
        (Some(r), _) => r,
        (None, Some(a)) => a,
        _ => bail!("ffprobe không cho biết tốc độ khung hình"),
    };
    let turn = s["side_data_list"]
        .as_array()
        .into_iter()
        .flatten()
        .find_map(|d| num(&d["rotation"]))
        .or_else(|| num(&s["tags"]["rotate"]))
        .unwrap_or(0.0);
    let quarter = (turn / 90.0).round() as i64;
    let (width, height) = if quarter % 2 != 0 { (h, w) } else { (w, h) };
    let video_s = num(&s["duration"]).filter(|d| *d > 0.0);
    let duration_s = num(&v["format"]["duration"]).or(video_s).unwrap_or(0.0);
    Ok(VideoInfo { width, height, fps, duration_s, video_s })
}

/// Cách đọc một đoạn video.
#[derive(Debug, Clone, Copy, Default)]
pub struct ReadOpts {
    pub start_s: f64,
    /// Bỏ chừng này khung (theo nhịp ra) sau `start_s`. Dùng để đoạn đọc từ giữa video ra đúng
    /// những khung như khi đọc liền từ đầu.
    pub skip: u64,
    /// Số khung tối đa trả về (không tính khung bỏ).
    pub max_frames: Option<u64>,
    /// Giảm tần số khung (None = giữ nguyên).
    pub fps: Option<f64>,
    /// Thu nhỏ khi cạnh dài vượt mức này.
    pub max_side: Option<usize>,
}

pub struct VideoReader {
    child: Child,
    out: BufReader<ChildStdout>,
    pub info: VideoInfo,
    /// FPS thực của các khung được đọc ra (có thể thấp hơn video gốc).
    pub out_fps: f64,
    /// Kích thước khung đọc ra và tỉ lệ so với video gốc.
    pub width: usize,
    pub height: usize,
    pub scale: f64,
    opts: ReadOpts,
    index: u64,
}

/// Kích thước khung đọc ra khi giới hạn cạnh dài (giữ tỉ lệ, số chẵn).
fn fit(w: usize, h: usize, max_side: Option<usize>) -> (usize, usize, f64) {
    match max_side {
        Some(m) if w.max(h) > m => {
            let s = m as f64 / w.max(h) as f64;
            let even = |v: usize| ((v as f64 * s / 2.0).round() as usize * 2).max(2);
            (even(w), even(h), s)
        }
        _ => (w, h, 1.0),
    }
}

impl VideoReader {
    /// Tỉ lệ khung đọc ra / khung gốc khi giới hạn cạnh dài.
    pub fn scale_for(info: &VideoInfo, max_side: Option<usize>) -> f64 {
        fit(info.width, info.height, max_side).2
    }

    pub fn open(path: &Path, info: &VideoInfo, opts: ReadOpts) -> Result<Self> {
        let out_fps = opts.fps.filter(|f| *f > 0.0).map(|f| f.min(info.fps)).unwrap_or(info.fps);
        let (width, height, scale) = fit(info.width, info.height, opts.max_side);
        let mut cmd = Command::new("ffmpeg");
        cmd.args(["-v", "error", "-nostdin"]);
        if opts.start_s > 0.0 {
            cmd.args(["-ss", &format!("{:.6}", opts.start_s)]);
        }
        cmd.arg("-i").arg(path).args(["-map", "0:v:0"]);
        // start_time=0: khung ra thứ n luôn ứng với giây start_s + n/fps, kể cả khi khung đầu
        // của video đến trễ hoặc tốc độ khung thay đổi.
        let mut vf = format!("fps=fps={out_fps}:start_time=0");
        if scale < 1.0 {
            vf += &format!(",scale={width}:{height}:flags=area");
        }
        cmd.args(["-vf", &vf, "-fps_mode", "passthrough"]);
        if let Some(n) = opts.max_frames {
            cmd.args(["-frames:v", &(n + opts.skip).to_string()]);
        }
        cmd.args(["-f", "rawvideo", "-pix_fmt", "bgr24", "pipe:1"]);
        let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn().context("chạy ffmpeg")?;
        let out = BufReader::with_capacity(1 << 16, child.stdout.take().unwrap());
        Ok(Self { child, out, info: info.clone(), out_fps, width, height, scale, opts, index: 0 })
    }

    /// Khung tiếp theo cùng thời điểm (giây, tính từ đầu video gốc). `None` = hết đoạn cần đọc.
    /// ffmpeg hỏng giữa chừng là LỖI, không được coi như hết video.
    pub fn next_frame(&mut self) -> Result<Option<(f64, Frame)>> {
        loop {
            let mut data = vec![0u8; self.width * self.height * 3];
            match self.out.read_exact(&mut data) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                    let st = self.child.wait()?;
                    if !st.success() {
                        bail!("ffmpeg đọc video bị lỗi ({st})");
                    }
                    return Ok(None);
                }
                Err(e) => return Err(e.into()),
            }
            let i = self.index;
            self.index += 1;
            if i >= self.opts.skip {
                let t = self.opts.start_s + i as f64 / self.out_fps;
                return Ok(Some((t, Frame { width: self.width, height: self.height, data })));
            }
        }
    }
}

impl Drop for VideoReader {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub struct VideoWriter {
    child: Child,
    input: Option<BufWriter<ChildStdin>>,
}

impl VideoWriter {
    pub fn create(path: &Path, width: usize, height: usize, fps: f64) -> Result<Self> {
        let mut child = Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "bgr24"])
            .args(["-s", &format!("{width}x{height}"), "-r", &format!("{fps}"), "-i", "pipe:0"])
            .args(["-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-pix_fmt", "yuv420p"])
            .arg(path)
            .stdin(Stdio::piped())
            .spawn()
            .context("chạy ffmpeg để ghi video")?;
        let input = Some(BufWriter::new(child.stdin.take().unwrap()));
        Ok(Self { child, input })
    }

    pub fn write(&mut self, f: &Frame) -> Result<()> {
        self.input.as_mut().unwrap().write_all(&f.data)?;
        Ok(())
    }

    pub fn finish(mut self) -> Result<()> {
        if let Some(mut i) = self.input.take() {
            i.flush()?;
        }
        let st = self.child.wait()?;
        if !st.success() {
            bail!("ffmpeg ghi video thất bại ({st})");
        }
        Ok(())
    }
}

/// Lưu một khung hình ra file ảnh (định dạng theo đuôi file), thu nhỏ nếu rộng quá `max_w`.
pub fn save_image(img: &Frame, path: &Path, max_w: usize) -> Result<()> {
    let mut child = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "bgr24"])
        .args(["-s", &format!("{}x{}", img.width, img.height), "-i", "pipe:0", "-frames:v", "1"])
        .args(["-vf", &format!("scale='min({max_w},iw)':-2"), "-q:v", "4"])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .context("chạy ffmpeg để lưu ảnh")?;
    child.stdin.take().unwrap().write_all(&img.data)?;
    if !child.wait()?.success() {
        bail!("ffmpeg lỗi khi lưu ảnh");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(stream: &str) -> VideoInfo {
        parse_probe(&format!(r#"{{"streams":[{{{stream}}}],"format":{{"duration":"12.5"}}}}"#)).unwrap()
    }

    /// Điện thoại quay dọc: file ghi 1920x1080 kèm xoay 90°, ffmpeg trả khung 1080x1920.
    #[test]
    fn portrait_phone_video_swaps_sides() {
        let base = r#""width":1920,"height":1080,"r_frame_rate":"60/1","avg_frame_rate":"60/1""#;
        let v = info(&format!(r#"{base},"side_data_list":[{{"rotation":-90}}]"#));
        assert_eq!((v.width, v.height), (1080, 1920));
        let v = info(&format!(r#"{base},"tags":{{"rotate":"270"}}"#));
        assert_eq!((v.width, v.height), (1080, 1920));
        let v = info(&format!(r#"{base},"side_data_list":[{{"side_data_type":"x"}},{{"rotation":180}}]"#));
        assert_eq!((v.width, v.height), (1920, 1080));
    }

    #[test]
    fn variable_frame_rate_uses_average() {
        let v = info(r#""width":1920,"height":1080,"r_frame_rate":"600/1","avg_frame_rate":"17982/300""#);
        assert!((v.fps - 59.94).abs() < 0.01, "{}", v.fps);
        let v = info(r#""width":1920,"height":1080,"r_frame_rate":"30000/1001","avg_frame_rate":"2997/100""#);
        assert!((v.fps - 29.97003).abs() < 1e-4);
    }

    #[test]
    fn missing_duration_is_unknown_not_an_error() {
        let v = parse_probe(r#"{"streams":[{"width":640,"height":480,"r_frame_rate":"30/1","avg_frame_rate":"0/0"}],"format":{}}"#).unwrap();
        assert_eq!((v.duration_s, v.fps), (0.0, 30.0));
        assert!(parse_probe(r#"{"streams":[],"format":{}}"#).is_err());
    }

    #[test]
    fn big_frames_are_shrunk_to_even_sizes() {
        assert_eq!(fit(3840, 2160, Some(1920)), (1920, 1080, 0.5));
        assert_eq!(fit(1080, 1920, Some(1920)), (1080, 1920, 1.0));
        let (w, h, s) = fit(2160, 3840, Some(1920));
        assert_eq!((w, h, s), (1080, 1920, 0.5));
    }
}
