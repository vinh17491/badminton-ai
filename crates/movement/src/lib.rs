//! Phân tích di chuyển của một người chơi từ chuỗi vị trí trên sân (mét).
//!
//! Đầu vào là các mẫu theo thời gian (đã qua homography từ điểm chân người chơi).
//! Nguyên tắc: mẫu có confidence thấp bị bỏ, khoảng mất dữ liệu dài không được
//! "nối" thành quãng đường, bước nhảy vượt tốc độ con người bị coi là nhiễu.
//! Nếu phần thời gian đo được quá ít thì KHÔNG trả về chỉ số (trạng thái `Insufficient`).

use court::{Point2, Side, dims, side_of};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    /// Thời điểm trong video, giây.
    pub t: f64,
    /// Vị trí trên sân; `None` nếu khung hình đó không thấy người chơi.
    pub pos: Option<Point2>,
    /// Độ tin cậy của phép đo vị trí, 0..=1.
    pub confidence: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Config {
    /// Mẫu dưới ngưỡng này bị coi như không đo được.
    pub min_confidence: f32,
    /// Tốc độ tối đa hợp lý của người chơi (m/s). Bước nhảy lớn hơn là nhiễu tracking.
    pub max_speed_mps: f64,
    /// Khoảng trống dài hơn ngưỡng này cắt đoạn: không cộng quãng đường qua khoảng trống.
    pub max_gap_s: f64,
    /// Khử rung: mỗi điểm lấy trung bình các mẫu cách nó không quá chừng này giây (0 = tắt).
    /// Tính theo thời gian để video 15 hay 60 khung/giây cho cùng kết quả.
    pub smooth_half_s: f64,
    /// Khi kiểm tra bước nhảy, hai mẫu gần nhau hơn mức này được coi như cách nhau chừng này:
    /// ở 60 khung/giây, sai số đo vài cm đã "nhanh" hơn 8 m/s.
    pub min_jump_dt_s: f64,
    /// Tỷ lệ thời gian đo được tối thiểu để công bố chỉ số.
    pub min_measured_fraction: f64,
    /// Kích thước ô heatmap (m).
    pub heatmap_cell_m: f64,
    /// Chỉ cộng quãng đường khi đã dịch khỏi điểm neo ít nhất chừng này (m) — chống rung.
    pub min_step_m: f64,
    /// Cửa sổ thời gian tối thiểu để đo tốc độ (giây).
    pub speed_window_s: f64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            min_confidence: 0.5,
            max_speed_mps: 8.0,
            max_gap_s: 0.5,
            smooth_half_s: 0.15,
            min_jump_dt_s: 1.0 / 15.0,
            min_measured_fraction: 0.6,
            heatmap_cell_m: 0.5,
            min_step_m: 0.15,
            speed_window_s: 0.2,
        }
    }
}

/// Lưới 3x3 trên nửa sân của người chơi: hàng = trước lưới / giữa / cuối sân,
/// cột = trái / giữa / phải (nhìn từ phía người chơi đó về phía lưới).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ZoneShare {
    /// `share[row][col]`, tổng = 1. row 0 = gần lưới, row 2 = cuối sân.
    pub share: [[f64; 3]; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Heatmap {
    pub cell_m: f64,
    pub cols: usize,
    pub rows: usize,
    /// Thời gian (giây) ở mỗi ô, `seconds[row * cols + col]`, row theo trục y.
    pub seconds: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Metrics {
    pub distance_m: f64,
    /// Tốc độ trung bình khi đang được đo (m/s).
    pub avg_speed_mps: f64,
    /// Tốc độ cao nhất sau khi khử rung (m/s).
    pub max_speed_mps: f64,
    pub side: Side,
    pub zones: ZoneShare,
    pub heatmap: Heatmap,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Quality {
    pub total_s: f64,
    pub measured_s: f64,
    pub measured_fraction: f64,
    pub low_confidence_samples: usize,
    pub rejected_jumps: usize,
    pub gaps: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Report {
    Measured { metrics: Metrics, quality: Quality },
    /// Không đủ dữ liệu: không đưa ra con số nào, chỉ báo chất lượng.
    Insufficient { quality: Quality, reason: String },
}

pub fn analyze(samples: &[Sample], cfg: &Config) -> Report {
    let total_s = match (samples.first(), samples.last()) {
        (Some(a), Some(b)) if b.t > a.t => b.t - a.t,
        _ => 0.0,
    };

    // 1. Lọc mẫu hợp lệ và chia đoạn theo khoảng trống.
    let mut low_conf = 0;
    let mut segments: Vec<Vec<(f64, Point2)>> = Vec::new();
    let mut cur: Vec<(f64, Point2)> = Vec::new();
    let mut gaps = 0;
    for s in samples {
        let Some(p) = s.pos.filter(|_| s.confidence >= cfg.min_confidence) else {
            if s.pos.is_some() {
                low_conf += 1;
            }
            continue;
        };
        if let Some(&(lt, _)) = cur.last() {
            if s.t - lt > cfg.max_gap_s {
                gaps += 1;
                segments.push(std::mem::take(&mut cur));
            }
        }
        cur.push((s.t, p));
    }
    if !cur.is_empty() {
        segments.push(cur);
    }

    // 2. Loại bước nhảy phi lý (ID switch, nhận nhầm người) trước khi khử rung.
    let mut rejected = 0;
    let mut clean: Vec<Vec<(f64, Point2)>> = Vec::new();
    for seg in &segments {
        rejected += split_jumps(seg, cfg, &mut clean);
    }

    // 3. Khử rung trong từng đoạn.
    let smoothed: Vec<Vec<(f64, Point2)>> = clean.iter().map(|s| smooth(s, cfg.smooth_half_s)).collect();

    let measured_s: f64 = smoothed
        .iter()
        .filter(|s| s.len() >= 2)
        .map(|s| s.last().unwrap().0 - s[0].0)
        .sum();
    let measured_fraction = if total_s > 0.0 { measured_s / total_s } else { 0.0 };
    let quality = Quality {
        total_s,
        measured_s,
        measured_fraction,
        low_confidence_samples: low_conf,
        rejected_jumps: rejected,
        gaps,
    };
    if measured_fraction < cfg.min_measured_fraction {
        return Report::Insufficient {
            reason: format!(
                "chỉ đo được {:.0}% thời gian (cần ≥ {:.0}%)",
                measured_fraction * 100.0,
                cfg.min_measured_fraction * 100.0
            ),
            quality,
        };
    }

    // 4. Quãng đường, tốc độ, phân bố thời gian.
    let cols = (dims::DOUBLES_WIDTH / cfg.heatmap_cell_m).ceil() as usize;
    let rows = (dims::LENGTH / cfg.heatmap_cell_m).ceil() as usize;
    let mut heat = vec![0.0; cols * rows];
    let mut distance = 0.0;
    let mut max_speed: f64 = 0.0;
    let mut near_s = 0.0;
    let mut far_s = 0.0;
    let mut weighted: Vec<(Point2, f64)> = Vec::new();
    for seg in smoothed.iter().filter(|s| s.len() >= 2) {
        // Quãng đường theo điểm neo: rung nhỏ quanh một chỗ không được cộng dồn.
        let mut anchor = seg[0].1;
        for &(_, p) in &seg[1..] {
            let d = anchor.dist(p);
            if d >= cfg.min_step_m {
                distance += d;
                anchor = p;
            }
        }
        // Phần dư cuối đoạn (< min_step_m) là di chuyển thật, chỉ cộng một lần.
        distance += anchor.dist(seg[seg.len() - 1].1);
        // Tốc độ đo trên cửa sổ ≥ speed_window_s. Bỏ hai đầu đoạn và chỗ mất mẫu: ở đó không đủ
        // mẫu để khử rung, sai số vài chục cm sẽ thành "tốc độ nhanh nhất".
        let (first, last) = (seg[0].0 + cfg.smooth_half_s, seg[seg.len() - 1].0 - cfg.smooth_half_s);
        let mid: Vec<_> = seg.iter().filter(|p| p.0 >= first && p.0 <= last).collect();
        let mut steps: Vec<f64> = seg.windows(2).map(|w| w[1].0 - w[0].0).collect();
        steps.sort_by(f64::total_cmp);
        let hole = 1.5 * steps[steps.len() / 2];
        let mut j = 0;
        let mut whole_from = 0; // từ mẫu này tới mẫu j không bị hụt
        for i in 0..mid.len() {
            while j < mid.len() && mid[j].0 - mid[i].0 < cfg.speed_window_s {
                j += 1;
                if j < mid.len() && mid[j].0 - mid[j - 1].0 > hole {
                    whole_from = j;
                }
            }
            if j >= mid.len() {
                break;
            }
            if i >= whole_from {
                max_speed = max_speed.max(mid[i].1.dist(mid[j].1) / (mid[j].0 - mid[i].0));
            }
        }
        for w in seg.windows(2) {
            let ((t0, p0), (t1, p1)) = (w[0], w[1]);
            let dt = t1 - t0;
            let mid = Point2::new((p0.x + p1.x) / 2.0, (p0.y + p1.y) / 2.0);
            match side_of(mid) {
                Side::Near => near_s += dt,
                Side::Far => far_s += dt,
            }
            let c = ((mid.x / cfg.heatmap_cell_m).floor().max(0.0) as usize).min(cols - 1);
            let r = ((mid.y / cfg.heatmap_cell_m).floor().max(0.0) as usize).min(rows - 1);
            heat[r * cols + c] += dt;
            weighted.push((mid, dt));
        }
    }
    let side = if near_s >= far_s { Side::Near } else { Side::Far };

    let mut share = [[0.0; 3]; 3];
    let mut on_side = 0.0;
    for (p, dt) in &weighted {
        if side_of(*p) != side {
            continue;
        }
        let (row, col) = zone_of(*p, side);
        share[row][col] += dt;
        on_side += dt;
    }
    if on_side > 0.0 {
        for r in share.iter_mut() {
            for v in r.iter_mut() {
                *v /= on_side;
            }
        }
    }

    Report::Measured {
        metrics: Metrics {
            distance_m: distance,
            avg_speed_mps: if measured_s > 0.0 { distance / measured_s } else { 0.0 },
            max_speed_mps: max_speed,
            side,
            zones: ZoneShare { share },
            heatmap: Heatmap { cell_m: cfg.heatmap_cell_m, cols, rows, seconds: heat },
        },
        quality,
    }
}

/// (hàng, cột) của vùng 3x3 trên nửa sân `side`, nhìn từ người chơi hướng về lưới.
fn zone_of(p: Point2, side: Side) -> (usize, usize) {
    let half = dims::NET_Y;
    // Khoảng cách từ lưới, 0..half.
    let from_net = match side {
        Side::Near => half - p.y,
        Side::Far => p.y - half,
    }
    .clamp(0.0, half - 1e-9);
    let row = (from_net / (half / 3.0)) as usize;
    // Người ở nửa gần nhìn về lưới: trái = x nhỏ. Nửa xa thì ngược lại.
    let x = match side {
        Side::Near => p.x,
        Side::Far => dims::DOUBLES_WIDTH - p.x,
    }
    .clamp(0.0, dims::DOUBLES_WIDTH - 1e-9);
    let col = (x / (dims::DOUBLES_WIDTH / 3.0)) as usize;
    (row.min(2), col.min(2))
}

/// Bỏ các mẫu nhảy xa hơn sức người, chờ tới khi vị trí quay lại chỗ chạy tới được. Riêng khi các
/// mẫu "nhảy" ở cách hẳn một quãng và ăn khớp với nhau thì đó là người khác hoặc bắt lại sau khi
/// lạc: cắt sang đoạn mới, không nối hai chỗ thành một cú chạy. Trả về số mẫu bị bỏ.
fn split_jumps(seg: &[(f64, Point2)], cfg: &Config, out: &mut Vec<Vec<(f64, Point2)>>) -> usize {
    const NEW_PLACE: usize = 3;
    /// Chân trụ và chân bước cách nhau tới hơn 1 m, nên lệch dưới mức này vẫn có thể là cùng người.
    const FAR_M: f64 = 1.5;
    let reachable = |a: &(f64, Point2), b: &(f64, Point2)| {
        let dt = b.0 - a.0;
        dt > 0.0 && a.1.dist(b.1) <= cfg.max_speed_mps * dt.max(cfg.min_jump_dt_s)
    };
    let mut rejected = 0;
    let mut kept: Vec<(f64, Point2)> = Vec::with_capacity(seg.len());
    let mut other: Vec<(f64, Point2)> = Vec::new();
    for s in seg {
        let Some(k) = kept.last() else {
            kept.push(*s);
            continue;
        };
        let far = k.1.dist(s.1) >= FAR_M;
        // Ở xa thì so với lúc bắt đầu nhảy: đợi đủ lâu thì chỗ nào cũng "chạy tới được".
        let waited = if far && !other.is_empty() { s.0 - other[0].0 } else { 0.0 };
        if reachable(&(k.0 + waited, k.1), s) {
            rejected += other.len();
            other.clear();
            kept.push(*s);
            continue;
        }
        if !far || other.last().is_some_and(|o| !reachable(o, s)) {
            rejected += other.len() + !far as usize;
            other.clear();
        }
        if far {
            other.push(*s);
            if other.len() >= NEW_PLACE {
                out.push(std::mem::replace(&mut kept, std::mem::take(&mut other)));
            }
        }
    }
    rejected += other.len();
    if !kept.is_empty() {
        out.push(kept);
    }
    rejected
}

fn smooth(seg: &[(f64, Point2)], half_s: f64) -> Vec<(f64, Point2)> {
    if half_s <= 0.0 || seg.len() < 3 {
        return seg.to_vec();
    }
    let (first, last) = (seg[0].0, seg[seg.len() - 1].0);
    let (mut lo, mut hi) = (0, 0);
    seg.iter()
        .map(|&(t, _)| {
            // Hẹp dần ở hai đầu đoạn để cửa sổ luôn cân: lệch một phía sẽ làm ngắn quãng đường.
            let half = half_s.min(t - first).min(last - t) + 1e-9;
            while seg[lo].0 < t - half {
                lo += 1;
            }
            while hi < seg.len() && seg[hi].0 <= t + half {
                hi += 1;
            }
            let n = (hi - lo) as f64;
            let (sx, sy) = seg[lo..hi].iter().fold((0.0, 0.0), |a, (_, p)| (a.0 + p.x, a.1 + p.y));
            (t, Point2::new(sx / n, sy / n))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FPS: f64 = 60.0;

    fn line_walk(from: Point2, to: Point2, secs: f64) -> Vec<Sample> {
        let n = (secs * FPS) as usize;
        (0..=n)
            .map(|i| {
                let a = i as f64 / n as f64;
                Sample {
                    t: i as f64 / FPS,
                    pos: Some(Point2::new(from.x + (to.x - from.x) * a, from.y + (to.y - from.y) * a)),
                    confidence: 0.9,
                }
            })
            .collect()
    }

    fn measured(r: Report) -> (Metrics, Quality) {
        match r {
            Report::Measured { metrics, quality } => (metrics, quality),
            Report::Insufficient { reason, .. } => panic!("expected measured, got: {reason}"),
        }
    }

    #[test]
    fn straight_walk_distance_and_speed() {
        // Đi 4 m trong 2 s = 2 m/s.
        let s = line_walk(Point2::new(3.0, 1.0), Point2::new(3.0, 5.0), 2.0);
        let (m, q) = measured(analyze(&s, &Config::default()));
        assert!((m.distance_m - 4.0).abs() < 0.2, "{}", m.distance_m);
        assert!((m.avg_speed_mps - 2.0).abs() < 0.1);
        assert!(m.max_speed_mps < 2.5);
        assert_eq!(m.side, Side::Near);
        assert_eq!(q.rejected_jumps, 0);
    }

    #[test]
    fn jitter_is_smoothed_not_counted_as_running() {
        // Đứng yên nhưng tracking rung ±5 cm mỗi khung → không được thành hàng chục mét.
        let s: Vec<Sample> = (0..600)
            .map(|i| Sample {
                t: i as f64 / FPS,
                pos: Some(Point2::new(3.0 + if i % 2 == 0 { 0.05 } else { -0.05 }, 2.0)),
                confidence: 0.9,
            })
            .collect();
        let (m, _) = measured(analyze(&s, &Config::default()));
        // Không chống rung sẽ ra 0.1 m × 599 ≈ 60 m.
        assert!(m.distance_m < 0.5, "{}", m.distance_m);
        assert!(m.max_speed_mps < 0.5, "{}", m.max_speed_mps);
    }

    #[test]
    fn teleport_jump_is_rejected() {
        let mut s = line_walk(Point2::new(1.0, 1.0), Point2::new(1.0, 3.0), 2.0);
        // Một khung bị nhận nhầm sang người ở nửa sân bên kia.
        s[60].pos = Some(Point2::new(5.0, 12.0));
        let (m, q) = measured(analyze(&s, &Config::default()));
        assert_eq!(q.rejected_jumps, 1);
        assert!((m.distance_m - 2.0).abs() < 0.3, "{}", m.distance_m);
    }

    #[test]
    fn long_gap_is_not_bridged() {
        let mut a = line_walk(Point2::new(1.0, 1.0), Point2::new(1.0, 2.0), 1.0);
        // Mất dấu 0.6 s, xuất hiện lại cách 1 m: không cộng 1 m "ảo" đó.
        let b: Vec<Sample> = line_walk(Point2::new(2.0, 2.0), Point2::new(2.0, 3.0), 1.0)
            .into_iter()
            .map(|mut x| {
                x.t += 1.6;
                x
            })
            .collect();
        a.extend(b);
        let (m, q) = measured(analyze(&a, &Config::default()));
        assert_eq!(q.gaps, 1);
        assert!((m.distance_m - 2.0).abs() < 0.3, "{}", m.distance_m);
    }

    #[test]
    fn insufficient_data_gives_no_numbers() {
        let mut s = line_walk(Point2::new(1.0, 1.0), Point2::new(1.0, 3.0), 2.0);
        for x in s.iter_mut().skip(30) {
            x.confidence = 0.2;
        }
        match analyze(&s, &Config::default()) {
            Report::Insufficient { quality, .. } => assert!(quality.low_confidence_samples > 0),
            Report::Measured { .. } => panic!("must not publish metrics"),
        }
    }

    #[test]
    fn zones_rear_court_far_side() {
        // Người ở nửa xa, đứng cuối sân bên trái của họ (x lớn khi nhìn từ camera).
        let s = line_walk(Point2::new(5.5, 12.8), Point2::new(5.5, 12.9), 2.0);
        let (m, _) = measured(analyze(&s, &Config::default()));
        assert_eq!(m.side, Side::Far);
        assert!(m.zones.share[2][0] > 0.99, "{:?}", m.zones.share);
        let total: f64 = m.heatmap.seconds.iter().sum();
        assert!((total - 2.0).abs() < 0.05);
    }

    /// Chạy qua lại 2 m theo hình sin, vị trí đo rung ngẫu nhiên vài cm, ở tần số khung bất kỳ.
    fn noisy_run(fps: f64, secs: f64) -> Vec<Sample> {
        let mut seed = 7u32;
        let mut noise = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((seed >> 8) as f64 / (1u32 << 24) as f64 - 0.5) * 0.24
        };
        (0..(secs * fps) as usize)
            .map(|i| {
                let t = i as f64 / fps;
                Sample { t, pos: Some(Point2::new(3.0 + (t * 1.5).sin() + noise(), 3.0 + noise())), confidence: 0.9 }
            })
            .collect()
    }

    /// Lỗi cũ: khử rung theo SỐ MẪU nên cùng một pha chạy, video 60 khung/giây ra quãng đường
    /// dài hơn hẳn 15 khung/giây và bị loại oan hàng loạt vị trí.
    #[test]
    fn distance_does_not_depend_on_frame_rate() {
        let (a, qa) = measured(analyze(&noisy_run(15.0, 60.0), &Config::default()));
        let (b, qb) = measured(analyze(&noisy_run(60.0, 60.0), &Config::default()));
        assert!((a.distance_m / b.distance_m - 1.0).abs() < 0.1, "15 fps {:.1} m, 60 fps {:.1} m", a.distance_m, b.distance_m);
        assert!((a.max_speed_mps - b.max_speed_mps).abs() < 0.8, "{:.2} / {:.2} m/s", a.max_speed_mps, b.max_speed_mps);
        assert!(qa.rejected_jumps + qb.rejected_jumps < 10, "{} / {}", qa.rejected_jumps, qb.rejected_jumps);
    }

    /// Lỗi cũ: tracker chuyển sang người khác cách 3 m thì vài khung sau quãng nhảy được chấp
    /// nhận như một cú chạy 8 m/s: thêm 3 m ảo và một "tốc độ nhanh nhất" bịa.
    #[test]
    fn switching_person_does_not_add_distance_or_top_speed() {
        let s: Vec<Sample> = (0..150)
            .map(|i| Sample { t: i as f64 / 15.0, pos: Some(Point2::new(if i < 75 { 1.0 } else { 4.0 }, 3.0)), confidence: 0.9 })
            .collect();
        let (m, _) = measured(analyze(&s, &Config::default()));
        assert!(m.distance_m < 0.2, "{} m", m.distance_m);
        assert!(m.max_speed_mps < 0.5, "{} m/s", m.max_speed_mps);
    }
}
