//! Đọc/ghi video qua tiến trình ffmpeg (ffmpeg dùng bộ giải mã phần cứng nếu có).
//! Video không bao giờ bị nạp toàn bộ vào RAM: đọc từng khung một.

use crate::frame::Frame;
use anyhow::{Context, Result, bail};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

#[derive(Debug, Clone, serde::Serialize)]
pub struct VideoInfo {
    pub width: usize,
    pub height: usize,
    pub fps: f64,
    pub duration_s: f64,
}

pub fn probe(path: &Path) -> Result<VideoInfo> {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries"])
        .arg("stream=width,height,r_frame_rate:format=duration")
        .args(["-of", "default=nw=1"])
        .arg(path)
        .output()
        .context("không chạy được ffprobe — hãy cài ffmpeg và thêm vào PATH")?;
    if !out.status.success() {
        bail!("ffprobe lỗi: {}", String::from_utf8_lossy(&out.stderr));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let get = |k: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(&format!("{k}=")))
            .map(str::trim)
            .with_context(|| format!("ffprobe không trả về {k}"))
    };
    let fps = {
        let r = get("r_frame_rate")?;
        match r.split_once('/') {
            Some((a, b)) => a.parse::<f64>()? / b.parse::<f64>()?,
            None => r.parse()?,
        }
    };
    Ok(VideoInfo {
        width: get("width")?.parse()?,
        height: get("height")?.parse()?,
        fps,
        duration_s: get("duration")?.parse().unwrap_or(0.0),
    })
}

pub struct VideoReader {
    child: Child,
    out: BufReader<ChildStdout>,
    pub info: VideoInfo,
    /// FPS thực của các khung được đọc ra (có thể thấp hơn video gốc).
    pub out_fps: f64,
    start_s: f64,
    index: u64,
}

impl VideoReader {
    /// `fps`: giảm tần số khung để xử lý nhanh hơn (None = giữ nguyên).
    pub fn open(path: &Path, start_s: f64, max_s: Option<f64>, fps: Option<f64>) -> Result<Self> {
        let info = probe(path)?;
        let out_fps = fps.map(|f| f.min(info.fps)).unwrap_or(info.fps);
        let mut cmd = Command::new("ffmpeg");
        cmd.args(["-v", "error", "-nostdin"]);
        if start_s > 0.0 {
            cmd.args(["-ss", &format!("{start_s}")]);
        }
        cmd.arg("-i").arg(path);
        if let Some(m) = max_s {
            cmd.args(["-t", &format!("{m}")]);
        }
        if out_fps < info.fps {
            cmd.args(["-vf", &format!("fps={out_fps}")]);
        }
        cmd.args(["-f", "rawvideo", "-pix_fmt", "bgr24", "pipe:1"]);
        let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn().context("chạy ffmpeg")?;
        let out = BufReader::with_capacity(info.width * info.height * 3 * 2, child.stdout.take().unwrap());
        Ok(Self { child, out, info, out_fps, start_s, index: 0 })
    }

    /// Khung tiếp theo cùng thời điểm (giây, tính từ đầu video gốc).
    pub fn next_frame(&mut self) -> Result<Option<(f64, Frame)>> {
        let (w, h) = (self.info.width, self.info.height);
        let mut data = vec![0u8; w * h * 3];
        match self.out.read_exact(&mut data) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(e) => return Err(e.into()),
        }
        let t = self.start_s + self.index as f64 / self.out_fps;
        self.index += 1;
        Ok(Some((t, Frame { width: w, height: h, data })))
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
