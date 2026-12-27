//! Phân tích video trên máy tính: chạy công cụ `badminton` (CLI) ở TIẾN TRÌNH RIÊNG —
//! model chỉ nạp khi người dùng bấm, tắt tiến trình là giải phóng hết (LOCAL_FIRST 11.4).
//! Các bước: bấm 4 góc sân → phân tích → gợi ý ảnh.
//! CLI tự lưu mốc sau mỗi đoạn 20 giây video: tạm dừng, tắt app hay mất điện rồi bấm phân tích lại
//! là chạy tiếp từ đoạn dở.

use crate::backend;
use serde::Deserialize;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub enum Job {
    Idle,
    Running { match_id: String, step: String, progress: f32 },
    Done { match_id: String, dir: PathBuf },
    Failed { match_id: String, error: String },
}

static JOB: Mutex<Job> = Mutex::new(Job::Idle);
/// Người dùng bấm "Tạm dừng".
static PAUSE: AtomicBool = AtomicBool::new(false);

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

/// Phân tích của trận này đang dở (đã có mốc, chưa có kết quả) → nút nên ghi "Phân tích tiếp".
#[allow(dead_code)] // chờ nút ở ui_match.rs
pub fn unfinished(match_id: &str) -> bool {
    let d = work_dir(match_id);
    d.join("checkpoint").join("00000.bin").is_file() && !d.join("movement.json").is_file()
}

/// Tạm dừng phân tích đang chạy. Bấm phân tích lại là chạy tiếp.
#[allow(dead_code)] // chờ nút ở ui_match.rs
pub fn pause() {
    PAUSE.store(true, Relaxed);
}

/// Góc sân bấm sai: lần phân tích sau mở lại cửa sổ bấm góc (vẫn hiện sẵn các góc cũ để kéo).
#[allow(dead_code)] // chờ nút ở ui_match.rs
pub fn redo_corners(match_id: &str) {
    let p = work_dir(match_id).join("court.json");
    let court = std::fs::read_to_string(&p).ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
    if let Some(mut v) = court {
        v["video_hash"] = "bấm lại".into();
        let _ = std::fs::write(&p, v.to_string());
    }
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
    PAUSE.store(false, Relaxed);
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

/// Vì sao một lượt chạy CLI không xong.
#[derive(Debug, PartialEq)]
enum Stop {
    /// Bắt đầu quay hoặc người dùng bấm tạm dừng: DỪNG HẲN, không được thử cách khác.
    Paused(&'static str),
    Failed(String),
}

fn run(cli: &Path, mid: &str, video: &Path, dir: &Path, gpu: bool, doubles: bool, _start_s: f64) -> Result<(), String> {
    let court = dir.join("court.json");
    // Đã bấm góc cho đúng video này thì lệnh thoát ngay, không mở cửa sổ. Video đã thay bằng file
    // khác thì cửa sổ mở ra với các góc cũ để kiểm tra lại.
    let st = Command::new(cli)
        .arg("calibrate")
        .arg(video)
        .args(["--at", "5", "--if-needed", "--out"])
        .arg(&court)
        .status()
        .map_err(|e| format!("không chạy được công cụ: {e}"))?;
    if !st.success() || !court.is_file() {
        return Err("Chưa bấm đủ 4 góc sân (cửa sổ đã đóng).".into());
    }
    let mut attempt = |use_gpu: bool, note: &str| -> Result<(), Stop> {
        let name = format!("Đang phân tích ({}{note})", if use_gpu { "GPU" } else { "CPU" });
        let mut cmd = Command::new(cli);
        // Không xuất video cả trận: ảnh gợi ý được cắt thẳng từ video gốc.
        cmd.arg("analyze").arg(video).arg("--court").arg(&court).arg("--out").arg(dir).args(["--fps", "15", "--no-video"]);
        if let Some(m) = models_dir(cli) {
            cmd.arg("--models").arg(m);
        }
        if doubles {
            cmd.arg("--doubles");
        }
        if use_gpu {
            cmd.arg("--gpu");
        }
        watch(cmd, &mut |p| {
            let f = p.as_ref().map_or(0.0, |p| p.0);
            if PAUSE.load(Relaxed) {
                return Err("Đã tạm dừng. Bấm phân tích để chạy tiếp từ chỗ dừng.");
            }
            if !backend::activity().as_mut().unwrap().progress(&mid.to_string(), f as f64) {
                return Err("Đã tạm dừng vì bắt đầu quay. Quay xong bấm phân tích để chạy tiếp từ chỗ dừng.");
            }
            if let Some((progress, detail)) = p {
                let now = Job::Running { match_id: mid.into(), step: format!("{name} · {detail}"), progress };
                if job() != now {
                    set(now);
                }
            }
            Ok(())
        })
    };
    first_success(gpu, &mut attempt)?;
    set(Job::Running { match_id: mid.into(), step: "Đang chọn ảnh đáng lưu".into(), progress: 1.0 });
    let st = Command::new(cli).arg("suggest").arg(dir).args(["--n", "12"]).status().map_err(|e| e.to_string())?;
    if !st.success() {
        return Err("Không gợi ý được ảnh.".into());
    }
    Ok(())
}

/// GPU trước nếu được chọn, GPU lỗi mới chuyển sang CPU (chạy tiếp từ mốc). Tạm dừng thì thôi hẳn.
fn first_success(gpu: bool, attempt: &mut dyn FnMut(bool, &str) -> Result<(), Stop>) -> Result<(), String> {
    let mut r = Err(Stop::Failed(String::new()));
    if gpu {
        r = attempt(true, "");
    }
    if matches!(r, Err(Stop::Failed(_))) {
        r = attempt(false, if gpu { ", GPU lỗi, sẽ chậm hơn nhiều" } else { "" });
    }
    r.map_err(|s| match s {
        Stop::Paused(why) => why.to_string(),
        Stop::Failed(e) => format!("Phân tích lỗi: {e}"),
    })
}

/// Chạy CLI và đọc tiến độ. `check` được hỏi trước khi chạy rồi ít nhất 5 lần mỗi giây, kể cả lúc
/// CLI im lặng (đang nạp model), nên bắt đầu quay là AI dừng ngay chứ không đợi dòng tiến độ sau.
fn watch(mut cmd: Command, check: &mut dyn FnMut(Option<(f32, String)>) -> Result<(), &'static str>) -> Result<(), Stop> {
    check(Some((0.0, "đang nạp model".into()))).map_err(Stop::Paused)?;
    let mut child = cmd.stdout(Stdio::null()).stderr(Stdio::piped()).spawn().map_err(|e| Stop::Failed(e.to_string()))?;
    let lines = read_lines(&mut child);
    let (mut last, mut error) = (None, String::new());
    loop {
        let more = match lines.recv_timeout(Duration::from_millis(200)) {
            Ok(l) => {
                match parse_progress(&l) {
                    Some(p) => last = Some(p),
                    // Lỗi chính nằm ở dòng "Error: …", các dòng sau chỉ là chi tiết.
                    None if !error.starts_with("Error: ") && !l.trim().is_empty() => error = l.trim().to_string(),
                    None => {}
                }
                true
            }
            Err(RecvTimeoutError::Timeout) => true,
            Err(RecvTimeoutError::Disconnected) => false,
        };
        if let Err(why) = check(last.clone()) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Stop::Paused(why));
        }
        if !more {
            break;
        }
    }
    match child.wait() {
        Ok(st) if st.success() => Ok(()),
        Ok(_) => Err(Stop::Failed(error.trim_start_matches("Error: ").to_string())),
        Err(e) => Err(Stop::Failed(e.to_string())),
    }
}

/// Tách stderr thành dòng theo cả `\r` lẫn `\n`, ở luồng riêng.
fn read_lines(child: &mut Child) -> Receiver<String> {
    let mut err = child.stderr.take().unwrap();
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let (mut buf, mut line) = ([0u8; 512], Vec::new());
        while let Ok(n @ 1..) = err.read(&mut buf) {
            for &b in &buf[..n] {
                if b == b'\r' || b == b'\n' {
                    if tx.send(String::from_utf8_lossy(&line).into_owned()).is_err() {
                        return;
                    }
                    line.clear();
                } else {
                    line.push(b);
                }
            }
        }
    });
    rx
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

/// "  120/630 khung · 14.3 khung/s · còn ~36 giây" → (0.19, "14.3 khung/s · còn ~36 giây").
/// Video không ghi độ dài thì không có phần trăm: "120 khung · …" → (0, "120 khung · …").
fn parse_progress(s: &str) -> Option<(f32, String)> {
    let t = s.trim();
    let (count, detail) = t.split_once(" khung · ")?;
    let num = |x: &str| x.trim().parse::<f32>().ok();
    match count.split_once('/') {
        Some((a, b)) => {
            let (a, b) = (num(a)?, num(b)?);
            (b > 0.0).then(|| ((a / b).clamp(0.0, 1.0), detail.to_string()))
        }
        None => num(count).map(|_| (0.0, t.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cấu trúc thật của movement.json (crate movement: serde tag "status", snake_case).
    #[test]
    fn summary_reads_movement_json() {
        let dir = std::env::temp_dir().join(format!("bm-sum-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("movement.json"), r#"{"analysis_fps":15.0,"frames":450,"players":[
            {"id":1,"side":"Near","report":{"status":"measured","metrics":{"distance_m":60.2,"avg_speed_mps":2.1,"max_speed_mps":5.0},"quality":{"measured_fraction":0.94}}},
            {"id":2,"side":"Far","report":{"status":"insufficient","reason":"chỉ đo được 20%","quality":{"measured_fraction":0.2}}}]}"#).unwrap();
        let s = summary(&dir);
        let p = s["players"].as_array().unwrap();
        assert_eq!(p[0]["status"], "measured");
        assert_eq!(p[0]["distance_m"], 60.2);
        assert_eq!(p[1]["status"], "insufficient");
        assert_eq!(p[1]["reason"], "chỉ đo được 20%");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn progress_line() {
        let p = |s| parse_progress(s);
        assert_eq!(p("  315/630 khung · 14.3 khung/s · còn ~22 giây   "), Some((0.5, "14.3 khung/s · còn ~22 giây".into())));
        assert_eq!(p("  0/630 khung · đang đo tốc độ"), Some((0.0, "đang đo tốc độ".into())));
        assert_eq!(p("  90 khung · 9.0 khung/s"), Some((0.0, "90 khung · 9.0 khung/s".into())));
        assert_eq!(p("Chạy tiếp từ 12:20 (đã xong 11100 khung ở lần trước)."), None);
        assert_eq!(p("Dùng hiệu chỉnh x/y"), None);
    }

    /// Lỗi cũ: đang phân tích bằng GPU mà bắt đầu quay thì lượt GPU bị dừng, nhưng app hiểu là "GPU
    /// lỗi" và nạp lại model chạy bằng CPU trong lúc quay (trái luật A3).
    #[test]
    fn pausing_for_recording_never_falls_back_to_cpu() {
        let mut tried = vec![];
        let r = first_success(true, &mut |gpu, _| {
            tried.push(gpu);
            Err(Stop::Paused("đang quay"))
        });
        assert_eq!((r, tried), (Err("đang quay".to_string()), vec![true]));

        let mut tried = vec![];
        let r = first_success(true, &mut |gpu, _| {
            tried.push(gpu);
            if gpu { Err(Stop::Failed("hết bộ nhớ GPU".into())) } else { Ok(()) }
        });
        assert_eq!((r, tried), (Ok(()), vec![true, false]), "GPU lỗi thật thì mới dùng CPU");
    }

    /// Tiến trình im lặng (đang nạp model) vẫn phải bị tắt ngay khi bắt đầu quay.
    #[test]
    fn silent_process_is_killed_quickly() {
        let mut cmd = Command::new(if cfg!(windows) { "ping" } else { "sleep" });
        cmd.args(if cfg!(windows) { vec!["-n", "30", "127.0.0.1"] } else { vec!["30"] });
        let t = std::time::Instant::now();
        let mut asked = 0;
        let r = watch(cmd, &mut |_| {
            asked += 1;
            if asked > 2 { Err("quay") } else { Ok(()) }
        });
        assert_eq!(r, Err(Stop::Paused("quay")));
        assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());

        // Đang quay sẵn thì không được mở tiến trình.
        let r = watch(Command::new("khong-co-chuong-trinh-nay"), &mut |_| Err("quay"));
        assert_eq!(r, Err(Stop::Paused("quay")));
    }
}
