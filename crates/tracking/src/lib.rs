//! Giữ ID người chơi ổn định suốt trận, làm việc trên toạ độ SÂN (mét), không phải pixel.
//!
//! Tận dụng luật cầu lông: trong một rally người chơi không sang nửa sân đối phương.
//! Mỗi "slot" người chơi gắn cố định với một nửa sân, và chỉ được ghép với người được
//! phát hiện trên nửa sân đó. Vì vậy không thể nhầm người trên với người dưới.
//! Trong đánh đôi, hai người cùng nửa sân vẫn có thể bị đổi ID khi đi sát nhau:
//! giới hạn này được ghi nhận, người dùng có thể sửa tay sau.

use court::{Point2, Side, in_doubles_area, side_of};
use serde::Serialize;

#[derive(Debug, Clone, Copy)]
pub struct Detection {
    /// Điểm chân người chơi trên sân (m).
    pub foot: Point2,
    pub score: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct Config {
    /// 1 = đánh đơn, 2 = đánh đôi.
    pub players_per_side: usize,
    pub max_speed_mps: f64,
    /// Bán kính ghép tối thiểu (m), cộng thêm phần tốc độ × thời gian mất dấu.
    pub base_gate_m: f64,
    /// Người đứng ngoài sân quá khoảng này (trọng tài, khán giả, sân bên cạnh) bị bỏ.
    pub area_margin_m: f64,
    /// Điểm tối thiểu để KHỞI TẠO một người chơi mới.
    pub init_score: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self { players_per_side: 1, max_speed_mps: 8.0, base_gate_m: 0.6, area_margin_m: 1.2, init_score: 0.6 }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Slot {
    pub id: usize,
    pub side: Side,
    pub last_t: f64,
    pub last: Point2,
    pub vel: (f64, f64),
}

pub struct Tracker {
    pub cfg: Config,
    pub slots: Vec<Slot>,
}

impl Tracker {
    pub fn new(cfg: Config) -> Self {
        Self { cfg, slots: Vec::new() }
    }

    /// Ghép phát hiện của khung tại thời điểm `t`. Trả về, cho mỗi slot (theo thứ tự `slots`),
    /// chỉ số detection được ghép hoặc `None` nếu khung này không thấy người đó.
    pub fn update(&mut self, t: f64, dets: &[Detection]) -> Vec<Option<usize>> {
        let valid: Vec<usize> =
            (0..dets.len()).filter(|&i| in_doubles_area(dets[i].foot, self.cfg.area_margin_m)).collect();
        let mut used = vec![false; dets.len()];
        let mut assigned: Vec<Option<usize>> = vec![None; self.slots.len()];

        for side in [Side::Near, Side::Far] {
            let slot_ids: Vec<usize> = (0..self.slots.len()).filter(|&s| self.slots[s].side == side).collect();
            let cand: Vec<usize> = valid.iter().copied().filter(|&i| side_of(dets[i].foot) == side).collect();
            let best = self.best_assignment(t, &slot_ids, &cand, dets);
            for (k, &s) in slot_ids.iter().enumerate() {
                if let Some(d) = best[k] {
                    assigned[s] = Some(d);
                    used[d] = true;
                }
            }
            // Khởi tạo slot mới nếu nửa sân này còn thiếu người.
            let mut free: Vec<usize> = cand.iter().copied().filter(|&i| !used[i]).collect();
            free.sort_by(|&a, &b| dets[b].score.total_cmp(&dets[a].score));
            let mut have = slot_ids.len();
            for i in free {
                if have >= self.cfg.players_per_side || dets[i].score < self.cfg.init_score {
                    break;
                }
                // Không khởi tạo chồng lên người đã có.
                if self.slots.iter().any(|s| s.side == side && s.last.dist(dets[i].foot) < 0.5) {
                    continue;
                }
                self.slots.push(Slot { id: 0, side, last_t: t, last: dets[i].foot, vel: (0.0, 0.0) });
                assigned.push(Some(i));
                used[i] = true;
                have += 1;
            }
        }

        // Cập nhật trạng thái.
        for (s, a) in self.slots.iter_mut().zip(&assigned) {
            if let Some(d) = *a {
                let p = dets[d].foot;
                let dt = t - s.last_t;
                if dt > 0.0 && dt < 0.5 {
                    let v = ((p.x - s.last.x) / dt, (p.y - s.last.y) / dt);
                    s.vel = (0.6 * s.vel.0 + 0.4 * v.0, 0.6 * s.vel.1 + 0.4 * v.1);
                } else {
                    s.vel = (0.0, 0.0);
                }
                s.last = p;
                s.last_t = t;
            }
        }
        // ID ổn định: nửa gần trước, rồi theo x (trái → phải) lúc khởi tạo.
        self.renumber();
        assigned
    }

    fn renumber(&mut self) {
        for (i, s) in self.slots.iter_mut().enumerate() {
            s.id = i + 1;
        }
    }

    fn predict(&self, s: &Slot, t: f64) -> (Point2, f64) {
        let dt = (t - s.last_t).max(0.0);
        let k = dt.min(0.3); // chỉ ngoại suy ngắn hạn
        let p = Point2::new(s.last.x + s.vel.0 * k, s.last.y + s.vel.1 * k);
        let gate = self.cfg.base_gate_m + self.cfg.max_speed_mps * dt;
        (p, gate)
    }

    /// Tìm phép ghép slot↔detection có tổng chi phí nhỏ nhất (số lượng nhỏ nên vét cạn).
    fn best_assignment(&self, t: f64, slots: &[usize], cand: &[usize], dets: &[Detection]) -> Vec<Option<usize>> {
        let preds: Vec<(Point2, f64)> = slots.iter().map(|&s| self.predict(&self.slots[s], t)).collect();
        let mut best = (f64::INFINITY, vec![None; slots.len()]);
        let mut cur = vec![None; slots.len()];
        fn rec(
            k: usize,
            cost: f64,
            preds: &[(Point2, f64)],
            cand: &[usize],
            dets: &[Detection],
            cur: &mut Vec<Option<usize>>,
            best: &mut (f64, Vec<Option<usize>>),
        ) {
            if cost >= best.0 {
                return;
            }
            if k == preds.len() {
                *best = (cost, cur.clone());
                return;
            }
            let (p, gate) = preds[k];
            for &d in cand {
                if cur.contains(&Some(d)) {
                    continue;
                }
                let dist = p.dist(dets[d].foot);
                if dist <= gate {
                    cur[k] = Some(d);
                    rec(k + 1, cost + dist, preds, cand, dets, cur, best);
                    cur[k] = None;
                }
            }
            // Bỏ trống slot này (người bị che/khuất) — phạt bằng bán kính ghép.
            rec(k + 1, cost + gate, preds, cand, dets, cur, best);
        }
        rec(0, 0.0, &preds, cand, dets, &mut cur, &mut best);
        best.1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn det(x: f64, y: f64) -> Detection {
        Detection { foot: Point2::new(x, y), score: 0.9 }
    }

    #[test]
    fn singles_two_players_keep_ids() {
        let mut tr = Tracker::new(Config::default());
        // Khung 1: người gần, người xa, trọng tài ngồi ngoài sân, khán giả xa.
        let f1 = [det(3.0, 2.0), det(3.0, 11.0), det(-2.5, 6.7), det(3.0, 20.0)];
        let a = tr.update(0.0, &f1);
        assert_eq!(tr.slots.len(), 2);
        assert_eq!(a, vec![Some(0), Some(1)]);
        // Khung 2: thứ tự detection bị đảo, mỗi người đi 5 cm.
        let f2 = [det(3.05, 11.0), det(3.05, 2.0)];
        let a = tr.update(1.0 / 30.0, &f2);
        assert_eq!(a, vec![Some(1), Some(0)]);
    }

    #[test]
    fn far_detection_never_steals_near_slot() {
        let mut tr = Tracker::new(Config::default());
        tr.update(0.0, &[det(3.0, 5.5), det(3.0, 11.0)]);
        // Người gần bị che; chỉ thấy một người ở nửa xa sát lưới.
        let a = tr.update(1.0 / 30.0, &[det(3.0, 7.2)]);
        assert_eq!(a[0], None);
        assert_eq!(a[1], None, "nhảy 3.8 m trong 1/30 s là phi lý");
    }

    #[test]
    fn reacquire_after_occlusion() {
        let mut tr = Tracker::new(Config::default());
        tr.update(0.0, &[det(3.0, 2.0)]);
        // Mất dấu 1 giây, xuất hiện lại cách 3 m: vẫn trong khả năng chạy (8 m/s).
        let a = tr.update(1.0, &[det(5.0, 4.0)]);
        assert_eq!(a, vec![Some(0)]);
        assert_eq!(tr.slots.len(), 1);
    }

    #[test]
    fn doubles_two_per_side() {
        let cfg = Config { players_per_side: 2, ..Config::default() };
        let mut tr = Tracker::new(cfg);
        tr.update(0.0, &[det(1.5, 2.0), det(4.5, 4.0), det(1.5, 9.0), det(4.5, 12.0), det(3.0, 3.0)]);
        // Người thứ 5 (đứng giữa) không được thêm vì nửa gần đã đủ 2.
        assert_eq!(tr.slots.len(), 4);
        assert_eq!(tr.slots.iter().filter(|s| s.side == Side::Near).count(), 2);
    }
}
