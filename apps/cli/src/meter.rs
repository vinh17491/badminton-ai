//! Tiến độ và thời gian còn lại, in ra stderr để app đọc. Tốc độ đo trên 30 giây gần nhất và chỉ
//! tính khung làm trong lần chạy này (phần lấy lại từ mốc không làm con số đẹp giả tạo).

use anyhow::{Context, Result};
use std::collections::VecDeque;
use std::io::Write;
use std::time::{Duration, Instant};

const WINDOW: Duration = Duration::from_secs(30);
/// Chưa đo đủ lâu thì chưa hứa thời gian.
const WARM_UP: Duration = Duration::from_secs(3);

pub struct Meter {
    total: Option<u64>,
    marks: VecDeque<(Instant, u64)>,
    printed: Option<Instant>,
}

impl Meter {
    pub fn new(done: u64, total: Option<u64>) -> Self {
        Self { total, marks: VecDeque::from([(Instant::now(), done)]), printed: None }
    }

    /// Lỗi nếu không ghi được nữa: app gọi mình đã tắt, không chạy ngầm tiếp. Mốc đã lưu vẫn còn.
    pub fn tick(&mut self, done: u64) -> Result<()> {
        let now = Instant::now();
        if self.printed.is_some_and(|p| now - p < Duration::from_millis(500)) {
            return Ok(());
        }
        self.printed = Some(now);
        self.print(now, done, '\r')
    }

    pub fn finish(&mut self, done: u64) -> Result<()> {
        self.total = Some(done);
        self.print(Instant::now(), done, '\n')
    }

    fn print(&mut self, now: Instant, done: u64, end: char) -> Result<()> {
        // Khung đầu tiên xong nghĩa là model đã nạp và chạy nóng: bắt đầu đo từ đây.
        if self.marks.len() == 1 {
            self.marks[0] = (now, done);
        }
        self.marks.push_back((now, done));
        while self.marks.len() > 2 && now - self.marks[1].0 >= WINDOW {
            self.marks.pop_front();
        }
        let (t0, d0) = self.marks[0];
        let rate = (now - t0 >= WARM_UP).then(|| (done - d0) as f64 / (now - t0).as_secs_f64());
        write!(std::io::stderr(), "  {:<70}{end}", line(done, self.total, rate)).context("không còn nơi nhận tiến độ, dừng")
    }
}

/// `315/630 khung · 14.3 khung/s · còn ~22 giây`. App đọc dòng này nên giữ nguyên dạng.
fn line(done: u64, total: Option<u64>, rate: Option<f64>) -> String {
    let of = total.map(|t| format!("/{}", t.max(done))).unwrap_or_default();
    let mut s = format!("{done}{of} khung");
    match rate.filter(|r| *r > 0.0) {
        Some(r) => {
            s += &format!(" · {r:.1} khung/s");
            if let Some(t) = total {
                s += &format!(" · còn ~{}", human(t.saturating_sub(done) as f64 / r));
            }
        }
        None => s += " · đang đo tốc độ",
    }
    s
}

fn human(s: f64) -> String {
    let m = (s / 60.0).round() as u64;
    match s {
        s if s < 90.0 => format!("{s:.0} giây"),
        _ if m < 60 => format!("{m} phút"),
        _ => format!("{} giờ {:02} phút", m / 60, m % 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_text() {
        assert_eq!(line(315, Some(630), Some(14.3)), "315/630 khung · 14.3 khung/s · còn ~22 giây");
        assert_eq!(line(3000, Some(36000), Some(40.0)), "3000/36000 khung · 40.0 khung/s · còn ~14 phút");
        assert_eq!(line(0, Some(36000), Some(8.0)), "0/36000 khung · 8.0 khung/s · còn ~1 giờ 15 phút");
        assert_eq!(line(10, Some(630), None), "10/630 khung · đang đo tốc độ");
        assert_eq!(line(10, None, Some(5.0)), "10 khung · 5.0 khung/s", "không biết độ dài thì không hứa");
        assert_eq!(line(631, Some(630), Some(5.0)), "631/631 khung · 5.0 khung/s · còn ~0 giây");
    }
}
