//! Từ người thấy trong từng khung → ai là ai, đứng đâu trên sân. Phần nhẹ, tính lại từ mốc
//! trong chưa tới một giây, dùng chung cho `analyze` (số liệu) và `suggest` (vẽ ảnh).

use crate::checkpoint::{People, Person};
use court::{Homography, Point2, Side, court_lines, dims};
use movement::{Report, Sample};
use vision::frame::{Bgr, Frame};
use vision::{BBox, Keypoint, L_ANKLE, R_ANKLE, SKELETON};

const COLORS: [Bgr; 4] = [[0, 165, 255], [255, 140, 0], [80, 220, 80], [220, 60, 220]];
const LINE: Bgr = [0, 255, 255];

#[derive(Debug, Clone, Copy)]
pub struct Foot {
    /// Pixel trên ảnh gốc.
    pub img: (f64, f64),
    pub court: Point2,
    pub confidence: f32,
}

pub struct Tracks {
    pub start_s: f64,
    pub fps: f64,
    pub slots: Vec<tracking::Slot>,
    /// `at[khung][slot]` = (số thứ tự người trong khung, điểm chân). Khung trước khi slot ra đời
    /// thì mảng ngắn hơn.
    pub at: Vec<Vec<Option<(usize, Foot)>>>,
    /// Số lần hai người cùng nửa sân [gần, xa] chập vào nhau mà không có gì để phân biệt lại.
    pub uncertain_ids: [u32; 2],
}

/// Điểm chân: trung điểm hai mắt cá nếu pose đủ tin cậy, nếu không thì đáy giữa khung người.
fn foot_point(b: &BBox, k: &[Keypoint; 17]) -> ((f64, f64), f32) {
    const THR: f32 = 0.3;
    let pts: Vec<&Keypoint> = [&k[L_ANKLE], &k[R_ANKLE]].into_iter().filter(|p| p.score >= THR).collect();
    if !pts.is_empty() {
        let n = pts.len() as f64;
        let x = pts.iter().map(|p| p.x as f64).sum::<f64>() / n;
        let y = pts.iter().map(|p| p.y as f64).sum::<f64>() / n;
        // Mắt cá cao hơn mặt sân vài cm; dịch xuống một chút theo chiều cao khung người.
        let y = y + 0.03 * (b.y2 - b.y1) as f64;
        return ((x, y), b.score * if pts.len() == 2 { 1.0 } else { 0.85 });
    }
    let (x, y) = b.bottom_center();
    ((x as f64, y as f64), b.score * 0.7)
}

pub fn follow(frames: &[People], h: &Homography, per_side: usize, start_s: f64, fps: f64) -> Tracks {
    let mut tracker = tracking::Tracker::new(tracking::Config { players_per_side: per_side, ..Default::default() });
    let mut at = Vec::with_capacity(frames.len());
    for (i, people) in frames.iter().enumerate() {
        let feet: Vec<(usize, Foot, Option<[f32; 6]>)> = people
            .iter()
            .enumerate()
            .filter_map(|(n, p)| {
                let (img, confidence) = foot_point(&p.bbox, &p.kps);
                Some((n, Foot { img, confidence, court: h.apply(Point2::new(img.0, img.1))? }, p.look))
            })
            .collect();
        let dets: Vec<tracking::Detection> =
            feet.iter().map(|(_, f, look)| tracking::Detection { foot: f.court, score: f.confidence, look: *look }).collect();
        let got = tracker.update(start_s + i as f64 / fps, &dets);
        at.push(got.into_iter().map(|d| d.map(|d| (feet[d].0, feet[d].1))).collect());
    }
    Tracks { start_s, fps, uncertain_ids: tracker.uncertain_ids, slots: tracker.slots, at }
}

impl Tracks {
    pub fn time(&self, frame: usize) -> f64 {
        self.start_s + frame as f64 / self.fps
    }

    /// Chuỗi vị trí của một người trên TOÀN BỘ đoạn phân tích. Khung chưa thấy người đó cũng
    /// được tính là không đo được: xuất hiện ở phút cuối thì không thể có số liệu cả trận.
    pub fn samples(&self, slot: usize) -> Vec<Sample> {
        self.at
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let f = a.get(slot).copied().flatten().map(|x| x.1);
                Sample { t: self.time(i), pos: f.map(|f| f.court), confidence: f.map_or(0.0, |f| f.confidence) }
            })
            .collect()
    }

    /// Số liệu từng người. Đánh đôi mà hai người mặc giống nhau và đã chập vào nhau thì từ đó
    /// không biết ai là ai: chỉ nói tổng của cả hai, không gán số cho từng người.
    pub fn reports(&self) -> Vec<Report> {
        let cfg = movement::Config::default();
        let mut r: Vec<Report> = (0..self.slots.len()).map(|s| movement::analyze(&self.samples(s), &cfg)).collect();
        for (side, n) in [Side::Near, Side::Far].into_iter().zip(self.uncertain_ids) {
            let pair: Vec<usize> = (0..r.len()).filter(|&s| self.slots[s].side == side).collect();
            if n == 0 || pair.len() != 2 {
                continue;
            }
            let total: Option<f64> = pair
                .iter()
                .map(|&s| match &r[s] {
                    Report::Measured { metrics, .. } => Some(metrics.distance_m),
                    _ => None,
                })
                .sum();
            for s in pair {
                if let Report::Measured { quality, .. } = &r[s] {
                    let both = total.map(|d| format!("; cả hai cộng lại chạy khoảng {d:.0} m")).unwrap_or_default();
                    r[s] = Report::Insufficient {
                        quality: quality.clone(),
                        reason: format!("hai người cùng nửa sân mặc giống nhau, đứng lẫn vào nhau {n} lần nên không tách được số liệu từng người{both}"),
                    };
                }
            }
        }
        r
    }

    /// Vẽ vạch sân, khung xương và sơ đồ nhìn từ trên xuống lên khung hình thứ `i`.
    pub fn draw(&self, f: &mut Frame, hinv: &Homography, people: &[Person], i: usize) {
        // Nét vẽ dày theo cỡ ảnh, để video 1080p vẫn nhìn rõ như 540p.
        let k = (f.width.max(f.height) as f64 / 960.0).max(1.0);
        let thin = k.round() as i64;
        // Vạch sân chiếu ngược lên ảnh — để kiểm tra hiệu chỉnh có khớp không.
        for (p, q) in court_lines() {
            if let (Some(a), Some(b)) = (hinv.apply(p), hinv.apply(q)) {
                f.line(a.x, a.y, b.x, b.y, LINE, thin);
            }
        }
        for (n, p) in people.iter().enumerate() {
            let slot = self.at[i].iter().position(|a| a.is_some_and(|a| a.0 == n));
            // Người không được ghép (trọng tài, người ngoài sân) vẽ xám.
            let col = slot.map(|s| COLORS[s % 4]).unwrap_or([150, 150, 150]);
            let b = &p.bbox;
            f.rect(b.x1 as f64, b.y1 as f64, b.x2 as f64, b.y2 as f64, col, 2 * thin);
            for (a, b) in SKELETON {
                let (a, b) = (p.kps[a], p.kps[b]);
                if a.score > 0.3 && b.score > 0.3 {
                    f.line(a.x as f64, a.y as f64, b.x as f64, b.y as f64, col, thin);
                }
            }
            let foot = foot_point(b, &p.kps).0;
            f.disc(foot.0, foot.1, 4.0 * k, [0, 0, 255]);
        }
        // Minimap nhìn từ trên xuống ở góc phải trên. Nửa xa ở trên, nửa gần ở dưới.
        let ppm = 13.0 * k;
        let (mw, mh) = ((dims::DOUBLES_WIDTH * ppm) as usize + 16, (dims::LENGTH * ppm) as usize + 16);
        let (ox, oy) = (f.width.saturating_sub(mw + 8), 8usize);
        f.darken(ox, oy, mw, mh, 0.35);
        let map = |p: Point2| (ox as f64 + 8.0 + p.x * ppm, oy as f64 + 8.0 + (dims::LENGTH - p.y) * ppm);
        for (p, q) in court_lines() {
            let (a, b) = (map(p), map(q));
            f.line(a.0, a.1, b.0, b.1, [230, 230, 230], thin);
        }
        // Vệt di chuyển 2 giây gần nhất.
        for s in 0..self.at[i].len() {
            let col = COLORS[s % 4];
            for j in i.saturating_sub((self.fps * 2.0) as usize)..=i {
                if let Some((_, p)) = self.at[j].get(s).copied().flatten() {
                    let (x, y) = map(p.court);
                    f.disc(x, y, if j == i { 4.0 * k } else { k }, col);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checkpoint::tests::person;

    fn court() -> Homography {
        Homography::from_doubles_corners([
            Point2::new(48.0, 535.0),
            Point2::new(947.0, 535.0),
            Point2::new(619.0, 344.0),
            Point2::new(357.0, 344.0),
        ])
        .unwrap()
    }

    fn stand(inv: &Homography, x: f64, y: f64) -> Person {
        let p = inv.apply(Point2::new(x, y)).unwrap();
        person(p.x as f32, p.y as f32)
    }

    /// Lỗi cũ: người chỉ xuất hiện 10 giây cuối của video 60 giây vẫn được báo "đo được 100%"
    /// và đưa ra quãng đường như thể đó là cả trận.
    #[test]
    fn late_player_is_not_reported_as_measured() {
        let (h, inv) = (court(), court().inverse().unwrap());
        let frames: Vec<People> = (0..900)
            .map(|i| {
                let mut f = vec![stand(&inv, 3.0, 2.0)];
                if i >= 750 {
                    f.push(stand(&inv, 3.0, 11.0));
                }
                f
            })
            .collect();
        let t = follow(&frames, &h, 1, 0.0, 15.0);
        assert_eq!(t.slots.iter().map(|s| s.side).collect::<Vec<_>>(), [Side::Near, Side::Far]);
        let r = t.reports();
        assert!(matches!(r[0], Report::Measured { .. }));
        match &r[1] {
            Report::Insufficient { quality, .. } => assert!((quality.measured_fraction - 1.0 / 6.0).abs() < 0.02),
            r => panic!("phải báo không đủ dữ liệu: {r:?}"),
        }
    }

    /// Đôi mặc giống nhau đi xuyên qua nhau: không gán số cho từng người.
    #[test]
    fn same_kit_partners_get_a_shared_total_only() {
        let (h, inv) = (court(), court().inverse().unwrap());
        let walk = |kit: [f32; 2]| -> Vec<People> {
            (0..450)
                .map(|i| {
                    let x = 3.0 + 2.0 * (i as f64 / 15.0).cos();
                    let mut v = vec![stand(&inv, x, 2.0), stand(&inv, 6.0 - x, 2.05)];
                    if (x - 3.0).abs() < 0.2 {
                        v.pop(); // che nhau
                    }
                    for (p, k) in v.iter_mut().zip(kit) {
                        p.look = Some([k; 6]);
                    }
                    v
                })
                .collect()
        };
        let same = follow(&walk([0.5, 0.5]), &h, 2, 0.0, 15.0).reports();
        assert_eq!(same.len(), 2);
        for r in &same {
            assert!(matches!(r, Report::Insufficient { reason, .. } if reason.contains("cả hai cộng lại")), "{r:?}");
        }
        let apart = follow(&walk([0.2, 0.9]), &h, 2, 0.0, 15.0).reports();
        assert!(apart.iter().all(|r| matches!(r, Report::Measured { .. })), "{apart:?}");
    }

    #[test]
    fn overlay_draws_on_any_frame_size() {
        let (h, inv) = (court(), court().inverse().unwrap());
        let frames = vec![vec![stand(&inv, 3.0, 2.0)]; 3];
        let t = follow(&frames, &h, 1, 5.0, 15.0);
        assert!((t.time(2) - 5.1333).abs() < 1e-3);
        for (w, hh) in [(960, 544), (100, 60), (1080, 1920)] {
            let mut f = Frame::new(w, hh, [0; 3]);
            t.draw(&mut f, &inv, &frames[2], 2);
            assert!(f.data.iter().any(|&v| v != 0));
        }
    }
}
