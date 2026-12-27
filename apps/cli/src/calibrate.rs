//! `badminton calibrate` — cửa sổ bấm 4 góc sân đôi trên một khung hình của video.
//!
//! Chuột trái: bấm góc / kéo góc đã có. Mũi tên: dịch góc đang chọn 1 pixel (Shift: 10).
//! Backspace: xoá góc cuối. Enter: lưu. Esc: thoát không lưu.

use crate::calib::{CourtFile, GRAB_RADIUS, Picker};
use anyhow::{Context, Result, bail};
use court::{CalibrationError, Point2, court_lines};
use minifb::{Key, KeyRepeat, MouseButton, MouseMode, Window, WindowOptions};
use std::path::{Path, PathBuf};
use vision::frame::{Bgr, Frame};
use vision::video::{ReadOpts, VideoReader, probe, save_image};

pub const CORNER_COLORS: [Bgr; 4] = [[0, 165, 255], [255, 120, 0], [60, 220, 60], [220, 60, 220]];
const COLOR_NAMES: [&str; 4] = ["cam", "xanh dương", "xanh lá", "tím"];
const MAX_W: f64 = 1600.0;
const MAX_H: f64 = 900.0;
const ZOOM: f64 = 4.0;
const LOUPE: usize = 200;

pub struct CalibArgs {
    pub video: PathBuf,
    pub at: f64,
    pub out: Option<PathBuf>,
    /// Lưu thẳng không mở cửa sổ.
    pub corners: Option<[Point2; 4]>,
    /// Đã có góc bấm cho đúng video này thì thôi; chưa có mà đóng cửa sổ thì báo lỗi.
    pub if_needed: bool,
    /// Xuất ảnh giao diện ra file (để kiểm tra), không mở cửa sổ.
    pub snapshot: Option<PathBuf>,
}

pub fn run(a: CalibArgs) -> Result<()> {
    let out = a.out.clone().unwrap_or_else(|| a.video.with_extension("court.json"));
    let info = probe(&a.video)?;
    if a.if_needed && already_done(&out, &a.video, (info.width, info.height))? {
        return Ok(());
    }
    // Video ngắn hơn thời điểm yêu cầu thì lấy khung ở giữa.
    let at = if info.duration_s > 0.0 && a.at >= info.duration_s - 0.5 { info.duration_s / 2.0 } else { a.at };
    let mut reader = VideoReader::open(&a.video, &info, ReadOpts { start_s: at, max_frames: Some(1), ..Default::default() })?;
    let (_, frame) = reader.next_frame()?.context("không đọc được khung hình tại thời điểm này")?;
    drop(reader);

    let mut picker = Picker::default();
    if let Some(c) = a.corners {
        picker.points = c.to_vec();
    } else if out.exists() {
        // Mở lại file cũ để chỉnh tiếp.
        if let Ok(f) = CourtFile::load(&out) {
            picker.points = f.corners_px.to_vec();
            eprintln!("Đã nạp góc từ {}", out.display());
        }
    }

    let scale = (MAX_W / frame.width as f64).min(MAX_H / frame.height as f64).min(1.0);
    let (dw, dh) = ((frame.width as f64 * scale) as usize, (frame.height as f64 * scale) as usize);
    let base = downscale(&frame, dw, dh, scale);

    if let Some(path) = &a.snapshot {
        let mouse = picker.points.last().map(|p| Point2::new(p.x + 3.0, p.y + 2.0));
        let img = render(&base, &frame, scale, &picker, mouse, picker.points.len().saturating_sub(1));
        save_image(&img, path, 8192)?;
        println!("đã lưu ảnh giao diện {}", path.display());
        return Ok(());
    }
    if a.corners.is_some() {
        return save(&a, &frame, &picker, &out);
    }

    let mut win = Window::new(&title(&picker), dw, dh, WindowOptions::default())
        .map_err(|e| anyhow::anyhow!("không mở được cửa sổ: {e}"))?;
    win.set_target_fps(60);
    let mut buf = vec![0u32; dw * dh];
    let mut prev_down = false;
    let mut selected = picker.points.len().saturating_sub(1);
    let mut last_mouse: Option<Point2> = None;
    let mut dirty = true;

    while win.is_open() {
        if win.is_key_pressed(Key::Escape, KeyRepeat::No) {
            println!("Đã thoát, không lưu.");
            return if a.if_needed { Err(anyhow::anyhow!("chưa xác nhận góc sân cho video này")) } else { Ok(()) };
        }
        let mouse = win.get_mouse_pos(MouseMode::Discard).map(|(x, y)| Point2::new(x as f64 / scale, y as f64 / scale));
        if mouse != last_mouse {
            last_mouse = mouse;
            dirty = true;
        }
        let down = win.get_mouse_down(MouseButton::Left);
        if let Some(m) = mouse {
            if down && !prev_down {
                picker.press(m, GRAB_RADIUS / scale.min(1.0));
                if let Some(i) = picker.nearest(m, GRAB_RADIUS / scale.min(1.0)) {
                    selected = i;
                }
                dirty = true;
            } else if down && picker.is_dragging() {
                picker.drag(m);
                dirty = true;
            }
        }
        if !down && prev_down {
            picker.release();
        }
        prev_down = down;

        if win.is_key_pressed(Key::Backspace, KeyRepeat::No) {
            picker.undo();
            selected = picker.points.len().saturating_sub(1);
            dirty = true;
        }
        let step = if win.is_key_down(Key::LeftShift) || win.is_key_down(Key::RightShift) { 10.0 } else { 1.0 };
        for (k, dx, dy) in [(Key::Left, -1.0, 0.0), (Key::Right, 1.0, 0.0), (Key::Up, 0.0, -1.0), (Key::Down, 0.0, 1.0)] {
            if win.is_key_pressed(k, KeyRepeat::Yes) {
                picker.nudge(selected, dx * step, dy * step);
                dirty = true;
            }
        }
        if win.is_key_pressed(Key::Enter, KeyRepeat::No) {
            match picker.homography() {
                Some(Ok(_)) => return save(&a, &frame, &picker, &out),
                _ => win.set_title(&format!("CHƯA LƯU ĐƯỢC — {}", title(&picker))),
            }
        }

        if dirty {
            let img = render(&base, &frame, scale, &picker, mouse, selected);
            for (o, px) in buf.iter_mut().zip(img.data.chunks_exact(3)) {
                *o = (px[2] as u32) << 16 | (px[1] as u32) << 8 | px[0] as u32;
            }
            win.set_title(&title(&picker));
            dirty = false;
        }
        win.update_with_buffer(&buf, dw, dh).map_err(|e| anyhow::anyhow!("{e}"))?;
    }
    println!("Đã đóng cửa sổ, không lưu.");
    if a.if_needed {
        bail!("chưa xác nhận góc sân cho video này");
    }
    Ok(())
}

/// Góc đã lưu có phải của chính video này không. File cũ chưa ghi nhận dạng video thì tin, miễn
/// là đúng cỡ hình.
fn already_done(court: &Path, video: &Path, size: (usize, usize)) -> Result<bool> {
    let Ok(f) = CourtFile::load(court) else { return Ok(false) };
    if (f.image_width, f.image_height) != size {
        return Ok(false);
    }
    Ok(match f.video_hash {
        Some(h) => h == crate::checkpoint::video_hash(video)?.1,
        None => true,
    })
}

fn title(p: &Picker) -> String {
    match (p.next_name(), p.homography()) {
        (Some(name), _) => {
            let i = p.points.len();
            format!(
                "Hiệu chỉnh sân — bấm góc {}/4: {} (sân ĐÔI, chấm {})   |   Backspace: xoá   Esc: thoát",
                i + 1,
                name.to_uppercase(),
                COLOR_NAMES[i]
            )
        }
        (None, Some(Err(CalibrationError::NotConvex | CalibrationError::WrongOrder))) => {
            "SAI THỨ TỰ GÓC — thứ tự phải là gần-trái, gần-phải, xa-phải, xa-trái. Backspace để bấm lại".into()
        }
        (None, Some(Err(e))) => format!("LỖI: {e}. Backspace để bấm lại"),
        _ => "Đủ 4 góc — kiểm tra VẠCH VÀNG có khớp vạch sân. Kéo góc / mũi tên để chỉnh. ENTER để lưu".into(),
    }
}

fn save(a: &CalibArgs, frame: &Frame, p: &Picker, out: &Path) -> Result<()> {
    let h = match p.homography() {
        Some(Ok(h)) => h,
        Some(Err(e)) => bail!("góc sân không hợp lệ: {e}"),
        None => bail!("cần đủ 4 góc"),
    };
    let f = CourtFile {
        version: 1,
        video: a.video.display().to_string(),
        at_s: a.at,
        video_hash: Some(crate::checkpoint::video_hash(&a.video)?.1),
        image_width: frame.width,
        image_height: frame.height,
        corners_px: p.points.clone().try_into().unwrap(),
        homography: h,
    };
    std::fs::write(out, serde_json::to_string_pretty(&f)?)?;
    let c = f.corners_px.map(|q| format!("{:.0},{:.0}", q.x, q.y)).join(";");
    println!("Đã lưu {}", out.display());
    println!("Góc sân: {c}");
    println!("Phân tích:  badminton analyze \"{}\" --court \"{}\" --gpu", a.video.display(), out.display());
    Ok(())
}

fn downscale(f: &Frame, w: usize, h: usize, scale: f64) -> Frame {
    if w == f.width && h == f.height {
        return f.clone();
    }
    let mut o = Frame::new(w, h, [0, 0, 0]);
    for y in 0..h {
        for x in 0..w {
            let s = f.sample(((x as f64 + 0.5) / scale - 0.5) as f32, ((y as f64 + 0.5) / scale - 0.5) as f32, [0; 3]);
            o.put(x as i64, y as i64, [s[0] as u8, s[1] as u8, s[2] as u8]);
        }
    }
    o
}

/// Vẽ toàn bộ giao diện từ trạng thái hiện tại. `mouse` theo toạ độ ảnh gốc.
pub fn render(base: &Frame, full: &Frame, scale: f64, p: &Picker, mouse: Option<Point2>, selected: usize) -> Frame {
    let mut img = base.clone();
    let d = |q: Point2| (q.x * scale, q.y * scale);
    let hom = p.homography();

    // Vạch sân chiếu ngược khi hiệu chỉnh hợp lệ — người dùng so với vạch thật.
    if let Some(Ok(h)) = &hom {
        if let Some(inv) = h.inverse() {
            for (a, b) in court_lines() {
                if let (Some(a), Some(b)) = (inv.apply(a), inv.apply(b)) {
                    let (a, b) = (d(a), d(b));
                    img.line(a.0, a.1, b.0, b.1, [0, 255, 255], 1);
                }
            }
        }
    }
    // Cạnh nối các góc đã bấm: trắng, hoặc đỏ nếu sai thứ tự.
    let edge = if matches!(hom, Some(Err(_))) { [0, 0, 255] } else { [255, 255, 255] };
    let n = p.points.len();
    for i in 0..n {
        if i + 1 < n || n == 4 {
            let (a, b) = (d(p.points[i]), d(p.points[(i + 1) % n]));
            img.line(a.0, a.1, b.0, b.1, edge, 1);
        }
    }
    for (i, q) in p.points.iter().enumerate() {
        let (x, y) = d(*q);
        img.disc(x, y, if i == selected { 8.0 } else { 6.0 }, [0, 0, 0]);
        img.disc(x, y, if i == selected { 6.0 } else { 4.0 }, CORNER_COLORS[i]);
    }
    // Chú thích màu cho góc kế tiếp: chấm nhấp nháy ở cạnh trái màn hình.
    if n < 4 {
        img.darken(0, img.height - 34, 34, 34, 0.3);
        img.disc(17.0, img.height as f64 - 17.0, 10.0, CORNER_COLORS[n]);
    }

    // Kính lúp: phóng to quanh con trỏ từ ảnh GỐC (độ phân giải đầy đủ).
    if let Some(m) = mouse {
        let (mx, my) = d(m);
        let ox = if mx < (LOUPE + 40) as f64 && my < (LOUPE + 40) as f64 { img.width - LOUPE - 10 } else { 10 };
        let oy = 10usize;
        for yy in 0..LOUPE {
            for xx in 0..LOUPE {
                let sx = m.x + (xx as f64 - LOUPE as f64 / 2.0) / ZOOM;
                let sy = m.y + (yy as f64 - LOUPE as f64 / 2.0) / ZOOM;
                let s = full.sample(sx as f32, sy as f32, [40, 40, 40]);
                img.put((ox + xx) as i64, (oy + yy) as i64, [s[0] as u8, s[1] as u8, s[2] as u8]);
            }
        }
        let (cx, cy) = ((ox + LOUPE / 2) as f64, (oy + LOUPE / 2) as f64);
        for (i, q) in p.points.iter().enumerate() {
            let (zx, zy) = (cx + (q.x - m.x) * ZOOM, cy + (q.y - m.y) * ZOOM);
            if (zx - cx).abs() < LOUPE as f64 / 2.0 && (zy - cy).abs() < LOUPE as f64 / 2.0 {
                img.disc(zx, zy, 4.0, CORNER_COLORS[i]);
            }
        }
        img.line(cx - 12.0, cy, cx - 3.0, cy, [0, 0, 255], 1);
        img.line(cx + 3.0, cy, cx + 12.0, cy, [0, 0, 255], 1);
        img.line(cx, cy - 12.0, cx, cy - 3.0, [0, 0, 255], 1);
        img.line(cx, cy + 3.0, cx, cy + 12.0, [0, 0, 255], 1);
        img.rect(ox as f64, oy as f64, (ox + LOUPE) as f64, (oy + LOUPE) as f64, [255, 255, 255], 1);
    }
    img
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lỗi cũ: thay video của trận bằng file khác (cùng tên, cùng cỡ hình) thì app vẫn dùng góc
    /// sân bấm cho video trước.
    #[test]
    fn corners_of_another_video_are_not_reused() {
        let d = crate::checkpoint::tests::temp("court");
        let (video, court) = (d.join("tran.mp4"), d.join("court.json"));
        std::fs::write(&video, vec![1u8; 200_000]).unwrap();
        let args = CalibArgs { video: video.clone(), at: 0.0, out: None, corners: None, if_needed: false, snapshot: None };
        let mut p = Picker::default();
        p.points = [(48.0, 535.0), (947.0, 535.0), (619.0, 344.0), (357.0, 344.0)].map(|(x, y)| Point2::new(x, y)).to_vec();
        assert!(!already_done(&court, &video, (960, 544)).unwrap());
        save(&args, &Frame::new(960, 544, [0; 3]), &p, &court).unwrap();
        assert!(already_done(&court, &video, (960, 544)).unwrap());
        assert!(!already_done(&court, &video, (1920, 1080)).unwrap());
        std::fs::write(&video, vec![2u8; 200_000]).unwrap();
        assert!(!already_done(&court, &video, (960, 544)).unwrap());
        std::fs::remove_dir_all(d).ok();
    }
}
