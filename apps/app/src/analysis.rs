//! Phân tích video trên máy tính: chạy công cụ `badminton` (CLI) ở TIẾN TRÌNH RIÊNG —
//! model chỉ nạp khi người dùng bấm, tắt tiến trình là giải phóng hết (LOCAL_FIRST 11.4).
//! Các bước: bấm 4 góc sân → phân tích → gợi ý ảnh.

use crate::backend;
use serde::Deserialize;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

#[derive(Debug, Clone, PartialEq)]
pub enum Job {
    Idle,
    Running { match_id: String, step: String, progress: f32 },
    Done { match_id: String, dir: PathBuf },
    Failed { match_id: String, error: String },
}

static JOB: Mutex<Job> = Mutex::new(Job::Idle);

pub fn job() -> Job {
    JOB.lock().unwrap().clone()
}

fn set(j: Job) {
    *JOB.lock().unwrap() = j;
    backend::bump();
}

pub fn reset() {
    set(Job::Idle);
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Suggestion {
    pub t: f64,
    pub file: String,
    pub caption: String,
    pub recommended: bool,
}

pub fn supported() -> bool {
    cfg!(not(any(target_os = "android", target_os = "ios", target_arch = "wasm32"))) && cli_path().is_some()
}

/// Tìm `badminton(.exe)` cạnh app, hoặc trong target/release khi chạy từ mã nguồn.
pub fn cli_path() -> Option<PathBuf> {
    let name = if cfg!(windows) { "badminton.exe" } else { "badminton" };
    let exe = std::env::current_exe().ok()?;
    let mut cands = vec![];
    if let Some(d) = exe.parent() {
        cands.push(d.join(name));
        cands.push(d.join("..").join("release").join(name));
    }
    cands.push(PathBuf::from("target/release").join(name));
    // Chuẩn hoá (bỏ `..`) để việc tìm thư mục models đi ngược lên đúng số cấp.
    cands.into_iter().find(|p| p.is_file()).map(|p| dunce_canonical(&p))
}

fn dunce_canonical(p: &Path) -> PathBuf {
    let c = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    // Windows trả về dạng \\?\D:\... — bỏ tiền tố để truyền cho chương trình khác.
    let s = c.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => c,
    }
}

pub fn work_dir(match_id: &str) -> PathBuf {
    backend::data_dir().join("analysis").join(match_id)
}

/// Kết quả phân tích còn trên máy (ví dụ app bị tắt trước khi chọn ảnh) → cho chọn tiếp,
/// không bắt phân tích lại.
pub fn previous(match_id: &str) -> Option<PathBuf> {
    let d = work_dir(match_id);
    d.join("suggestions.json").is_file().then_some(d)
}

pub fn suggestions(dir: &Path) -> Vec<Suggestion> {
    std::fs::read_to_string(dir.join("suggestions.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// Tóm tắt từ movement.json để đăng kèm trận (nhẹ, vài trăm byte).
pub fn summary(dir: &Path) -> serde_json::Value {
    let v: serde_json::Value = std::fs::read_to_string(dir.join("movement.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let players: Vec<serde_json::Value> = v["players"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|p| {
            let r = &p["report"];
            serde_json::json!({
                "id": p["id"], "side": p["side"], "status": r["status"],
                "distance_m": r["metrics"]["distance_m"], "avg_speed": r["metrics"]["avg_speed_mps"],
                "max_speed": r["metrics"]["max_speed_mps"], "measured": r["quality"]["measured_fraction"],
                "reason": r["reason"],
            })
        })
        .collect();
    serde_json::json!({ "players": players, "frames": v["frames"], "fps": v["analysis_fps"] })
}

/// Bắt đầu phân tích ở luồng nền. Từ chối nếu đang quay (máy trạng thái).
pub fn start(match_id: String, video: PathBuf, gpu: bool, doubles: bool) -> Result<(), String> {
    let start_s = {
        let mut g = backend::activity();
        g.as_mut().unwrap().request_analysis(match_id.clone()).map_err(|e| e.to_string())?
    };
    let fail = |msg: &str| {
        let _ = backend::activity().as_mut().unwrap().finish_analysis();
        Err(msg.to_string())
    };
    let Some(cli) = cli_path() else {
        return fail("Không tìm thấy công cụ phân tích (badminton.exe) cạnh app.");
    };
    if models_dir(&cli).is_none() {
        return fail("Chưa có model AI. Chạy scripts\\download_models.ps1 một lần (tải model + ffmpeg).");
    }
    if !has_ffmpeg(&cli) {
        return fail("Chưa có ffmpeg. Chạy scripts\\download_models.ps1 một lần (tải model + ffmpeg).");
    }
    let dir = work_dir(&match_id);
    let _ = std::fs::create_dir_all(&dir);
    set(Job::Running { match_id: match_id.clone(), step: "Bấm 4 góc sân trong cửa sổ mới".into(), progress: 0.0 });
    std::thread::spawn(move || {
        let r = run(&cli, &match_id, &video, &dir, gpu, doubles, start_s);
        let _ = backend::activity().as_mut().unwrap().finish_analysis();
        match r {
            Ok(()) => set(Job::Done { match_id, dir }),
            Err(e) => set(Job::Failed { match_id, error: e }),
        }
    });
    Ok(())
}

fn run(cli: &Path, mid: &str, video: &Path, dir: &Path, gpu: bool, doubles: bool, _start_s: f64) -> Result<(), String> {
    let court = dir.join("court.json");
    if !court.is_file() {
        let st = Command::new(cli)
            .arg("calibrate")
            .arg(video)
            .args(["--at", "5", "--out"])
            .arg(&court)
            .status()
            .map_err(|e| format!("không chạy được công cụ: {e}"))?;
        if !st.success() || !court.is_file() {
            return Err("Chưa bấm đủ 4 góc sân (cửa sổ đã đóng).".into());
        }
    }
    let attempt = |use_gpu: bool| -> Result<(), String> {
        set(Job::Running {
            match_id: mid.into(),
            step: if use_gpu { "Đang phân tích (GPU)".into() } else { "Đang phân tích (CPU)".into() },
            progress: 0.0,
        });
        let mut cmd = Command::new(cli);
        cmd.arg("analyze").arg(video).arg("--court").arg(&court).arg("--out").arg(dir).args(["--fps", "15"]);
        if let Some(m) = models_dir(cli) {
            cmd.arg("--models").arg(m);
        }
        if doubles {
            cmd.arg("--doubles");
        }
        if use_gpu {
            cmd.arg("--gpu");
        }
        let mut child = cmd.stdout(Stdio::null()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
        let mut err = child.stderr.take().unwrap();
        let mut buf = [0u8; 512];
        let mut line = String::new();
        let mut tail = String::new();
        loop {
            let n = err.read(&mut buf).unwrap_or(0);
            if n == 0 {
                break;
            }
            for ch in String::from_utf8_lossy(&buf[..n]).chars() {
                if ch == '\r' || ch == '\n' {
                    if let Some(p) = parse_progress(&line) {
                        if !backend::activity().as_mut().unwrap().progress(&mid.to_string(), p as f64) {
                            let _ = child.kill();
                            return Err("Đã tạm dừng vì bắt đầu quay.".into());
                        }
                        set(Job::Running {
                            match_id: mid.into(),
                            step: if use_gpu { "Đang phân tích (GPU)".into() } else { "Đang phân tích (CPU)".into() },
                            progress: p,
                        });
                    } else if !line.trim().is_empty() {
                        tail = line.clone();
                    }
                    line.clear();
                } else {
                    line.push(ch);
                }
            }
        }
        let st = child.wait().map_err(|e| e.to_string())?;
        if st.success() { Ok(()) } else { Err(format!("Phân tích lỗi: {tail}")) }
    };
    if !(gpu && attempt(true).is_ok()) {
        attempt(false)?;
    }
    set(Job::Running { match_id: mid.into(), step: "Đang chọn ảnh đáng lưu".into(), progress: 1.0 });
    let st = Command::new(cli).arg("suggest").arg(dir).args(["--n", "12"]).status().map_err(|e| e.to_string())?;
    if !st.success() {
        return Err("Không gợi ý được ảnh.".into());
    }
    Ok(())
}

/// ffmpeg trong PATH hoặc đặt cạnh công cụ phân tích (Windows tìm thư mục của chương trình trước).
fn has_ffmpeg(cli: &Path) -> bool {
    let local = cli.parent().map(|d| d.join(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" }));
    if local.is_some_and(|p| p.is_file()) {
        return true;
    }
    Command::new("ffmpeg").arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

fn models_dir(cli: &Path) -> Option<PathBuf> {
    let mut d = cli.parent()?.to_path_buf();
    for _ in 0..4 {
        if d.join("models").join("yolox_m_humanart.onnx").is_file() {
            return Some(d.join("models"));
        }
        d = d.parent()?.to_path_buf();
    }
    None
}

/// "  120/630 khung · ..." → 0.19
fn parse_progress(s: &str) -> Option<f32> {
    let t = s.trim();
    let (a, rest) = t.split_once('/')?;
    let b = rest.split_whitespace().next()?;
    let (a, b): (f32, f32) = (a.trim().parse().ok()?, b.parse().ok()?);
    (b > 0.0).then(|| (a / b).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    /// Cấu trúc thật của movement.json (crate movement: serde tag "status", snake_case).
    #[test]
    fn summary_reads_movement_json() {
        let dir = std::env::temp_dir().join(format!("bm-sum-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("movement.json"), r#"{"analysis_fps":15.0,"frames":450,"players":[
            {"id":1,"side":"Near","report":{"status":"measured","metrics":{"distance_m":60.2,"avg_speed_mps":2.1,"max_speed_mps":5.0},"quality":{"measured_fraction":0.94}}},
            {"id":2,"side":"Far","report":{"status":"insufficient","reason":"chỉ đo được 20%","quality":{"measured_fraction":0.2}}}]}"#).unwrap();
        let s = super::summary(&dir);
        let p = s["players"].as_array().unwrap();
        assert_eq!(p[0]["status"], "measured");
        assert_eq!(p[0]["distance_m"], 60.2);
        assert_eq!(p[1]["status"], "insufficient");
        assert_eq!(p[1]["reason"], "chỉ đo được 20%");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn progress_line() {
        assert_eq!(super::parse_progress("  315/630 khung · 14.3 khung/s · còn ~22s"), Some(0.5));
        assert_eq!(super::parse_progress("Dùng hiệu chỉnh x"), None);
    }
}
