//! Giữ ID người chơi ổn định suốt trận, làm việc trên toạ độ SÂN (mét), không phải pixel.
//!
//! Tận dụng luật cầu lông: trong một rally người chơi không sang nửa sân đối phương.
//! Mỗi "slot" người chơi gắn cố định với một nửa sân, và chỉ được ghép với người được
//! phát hiện trên nửa sân đó. Vì vậy không thể nhầm người trên với người dưới.
//!
//! Đánh đôi: hai người cùng nửa sân che nhau liên tục, chỉ nhìn chuyển động thì sớm muộn cũng
//! đổi ID. Khi màu quần áo hai người khác nhau rõ thì dùng thêm màu để giữ và sửa lại ID. Khi
//! không khác nhau thì KHÔNG đoán bừa là đúng: đếm số lần chập vào nhau (`uncertain_ids`) để nơi
//! hiển thị báo số liệu từng người không chắc chắn.

use court::{Point2, Side, in_doubles_area, side_of};
use serde::Serialize;

/// Màu áo rồi màu quần (BGR, 0..=1).
pub type Look = [f32; 6];

#[derive(Debug, Clone, Copy)]
pub struct Detection {
    /// Điểm chân người chơi trên sân (m).
    pub foot: Point2,
    pub score: f32,
    pub look: Option<Look>,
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
    /// Muốn thành người chơi thì phải có lúc đứng trong sân (cho lệch vạch chừng này).
    pub on_court_margin_m: f64,
    /// Điểm tối thiểu để KHỞI TẠO một người chơi mới.
    pub init_score: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            players_per_side: 1,
            max_speed_mps: 8.0,
            base_gate_m: 0.6,
            area_margin_m: 1.2,
            on_court_margin_m: 0.3,
            init_score: 0.6,
        }
    }
}

/// Hai bộ quần áo khác nhau từ mức này mới dùng màu để phân biệt.
const DISTINCT: f32 = 0.1;
/// Màu nói ngược lại ID đang giữ liên tục chừng này giây thì đổi lại.
const SWAP_AFTER_S: f64 = 0.4;
/// Người đang theo đứng ngoài sân chừng này giây trong khi có người khác trong sân → theo người kia.
const TAKEOVER_S: f64 = 1.0;

#[derive(Debug, Clone, Serialize)]
pub struct Slot {
    pub id: usize,
    pub side: Side,
    pub last_t: f64,
    pub last: Point2,
    pub vel: (f64, f64),
    /// Màu quần áo trung bình và số lần đã đo.
    pub look: Option<Look>,
    look_n: u32,
    /// Từ lúc nào người này đứng ngoài sân mà có người khác trong sân.
    replaced_since: Option<f64>,
}

pub struct Tracker {
    pub cfg: Config,
    pub slots: Vec<Slot>,
    /// Số lần hai người cùng nửa sân chập vào nhau rồi tách ra mà màu áo không giúp phân biệt.
    /// Theo từng nửa sân: [gần, xa].
    pub uncertain_ids: [u32; 2],
    /// Theo từng nửa sân: màu nói ID đang bị đổi (giây tích luỹ), và đang chập vào nhau.
    swapped_s: [f64; 2],
    merged: [bool; 2],
    last_t: Option<f64>,
}

impl Tracker {
    pub fn new(cfg: Config) -> Self {
        Self { cfg, slots: Vec::new(), uncertain_ids: [0; 2], swapped_s: [0.0; 2], merged: [false; 2], last_t: None }
    }

    /// Ghép phát hiện của khung tại thời điểm `t`. Trả về, cho mỗi slot (theo thứ tự `slots`),
    /// chỉ số detection được ghép hoặc `None` nếu khung này không thấy người đó.
    pub fn update(&mut self, t: f64, dets: &[Detection]) -> Vec<Option<usize>> {
        let frame_dt = self.last_t.map_or(0.0, |l| (t - l).clamp(0.0, 0.2));
        self.last_t = Some(t);
        let valid: Vec<usize> =
            (0..dets.len()).filter(|&i| in_doubles_area(dets[i].foot, self.cfg.area_margin_m)).collect();
        let mut used = vec![false; dets.len()];
        let mut assigned: Vec<Option<usize>> = vec![None; self.slots.len()];

        for (n, side) in [Side::Near, Side::Far].into_iter().enumerate() {
            let slot_ids: Vec<usize> = (0..self.slots.len()).filter(|&s| self.slots[s].side == side).collect();
            let cand: Vec<usize> = valid.iter().copied().filter(|&i| side_of(dets[i].foot) == side).collect();
            let best = self.best_assignment(t, &slot_ids, &cand, dets);
            for (k, &s) in slot_ids.iter().enumerate() {
                if let Some(d) = best[k] {
                    assigned[s] = Some(d);
                    used[d] = true;
                }
            }
            // Người còn dư đang đứng trong sân, rõ nhất trước.
            let mut free: Vec<usize> = cand
                .iter()
                .copied()
                .filter(|&i| !used[i] && dets[i].score >= self.cfg.init_score && self.on_court(dets[i].foot))
                .collect();
            free.sort_by(|&a, &b| dets[b].score.total_cmp(&dets[a].score));
            self.take_over(t, &slot_ids, &mut assigned, &mut free, dets);
            if let [a, b] = slot_ids[..] {
                self.check_pair(n, a, b, frame_dt, &mut assigned, dets);
            }
            // Khởi tạo slot mới nếu nửa sân này còn thiếu người.
            let mut have = slot_ids.len();
            for i in free {
                if have >= self.cfg.players_per_side {
                    break;
                }
                // Không khởi tạo chồng lên người đã có.
                if self.slots.iter().any(|s| s.side == side && s.last.dist(dets[i].foot) < 0.5) {
                    continue;
                }
                self.slots.push(Slot {
                    id: self.slots.len() + 1,
                    side,
                    last_t: t,
                    last: dets[i].foot,
                    vel: (0.0, 0.0),
                    look: None,
                    look_n: 0,
                    replaced_since: None,
                });
                assigned.push(Some(i));
                have += 1;
            }
        }

        self.learn_looks(&assigned, dets, frame_dt);
        for (s, a) in self.slots.iter_mut().zip(&assigned) {
            let Some(d) = *a else { continue };
            let p = dets[d].foot;
            let dt = t - s.last_t;
            if dt > 0.0 && dt < 0.5 {
                let v = ((p.x - s.last.x) / dt, (p.y - s.last.y) / dt);
                // Hằng số thời gian cố định, để 60 khung/giây không rung hơn 15 khung/giây.
                let k = 1.0 - (-dt / 0.13).exp();
                s.vel = (s.vel.0 + (v.0 - s.vel.0) * k, s.vel.1 + (v.1 - s.vel.1) * k);
            } else {
                s.vel = (0.0, 0.0);
            }
            s.last = p;
            s.last_t = t;
        }
        assigned
    }

    fn on_court(&self, p: Point2) -> bool {
        in_doubles_area(p, self.cfg.on_court_margin_m)
    }

    /// Slot đang bám người đứng ngoài sân (khán giả, người ra nghỉ) mà trong sân có người chưa ai
    /// theo → chuyển sang người trong sân.
    fn take_over(&mut self, t: f64, slots: &[usize], assigned: &mut [Option<usize>], free: &mut Vec<usize>, dets: &[Detection]) {
        for &s in slots {
            let outside = assigned[s].is_some_and(|d| !self.on_court(dets[d].foot));
            if !outside || free.is_empty() {
                self.slots[s].replaced_since = None;
                continue;
            }
            if t - *self.slots[s].replaced_since.get_or_insert(t) >= TAKEOVER_S {
                let d = free.remove(0);
                assigned[s] = Some(d);
                let slot = &mut self.slots[s];
                (slot.last, slot.last_t, slot.vel) = (dets[d].foot, t, (0.0, 0.0));
                (slot.look, slot.look_n, slot.replaced_since) = (None, 0, None);
            }
        }
    }

    /// Hai người cùng nửa sân: đổi lại ID nếu màu áo nói rõ là đang nhầm, và đếm những lần chập
    /// vào nhau không phân biệt được.
    fn check_pair(&mut self, side: usize, a: usize, b: usize, dt: f64, assigned: &mut [Option<usize>], dets: &[Detection]) {
        let sep = self.looks_apart(a, b);
        let place = |s: usize| assigned[s].map_or(self.slots[s].last, |d| dets[d].foot);
        let gap = place(a).dist(place(b));
        let both = assigned[a].is_some() && assigned[b].is_some();
        if sep.is_some() {
            self.merged[side] = false;
        } else if gap < 0.4 || (!both && gap < 1.0) {
            self.merged[side] = true;
        } else if both && gap > 1.2 && std::mem::take(&mut self.merged[side]) {
            self.uncertain_ids[side] += 1;
        }

        let (Some(da), Some(db), Some(_)) = (assigned[a], assigned[b], sep) else { return };
        // > 0: áo của người đang mang ID này giống người kia hơn.
        let wrong = (self.look_against(a, b, &dets[da]) + self.look_against(b, a, &dets[db])) as f64 / 2.0;
        self.swapped_s[side] = (self.swapped_s[side] + wrong * dt).clamp(0.0, 2.0 * SWAP_AFTER_S);
        if self.swapped_s[side] >= SWAP_AFTER_S {
            self.swapped_s[side] = 0.0;
            assigned.swap(a, b);
            let (x, y) = (self.slots[a].clone(), self.slots[b].clone());
            (self.slots[a].last, self.slots[a].last_t, self.slots[a].vel) = (y.last, y.last_t, y.vel);
            (self.slots[b].last, self.slots[b].last_t, self.slots[b].vel) = (x.last, x.last_t, x.vel);
        }
    }

    /// Khoảng cách màu giữa hai slot nếu đủ khác nhau để tin được.
    fn looks_apart(&self, a: usize, b: usize) -> Option<f32> {
        let (a, b) = (&self.slots[a], &self.slots[b]);
        let d = look_dist(&a.look?, &b.look?);
        (a.look_n >= 5 && b.look_n >= 5 && d >= DISTINCT).then_some(d)
    }

    /// -1: đúng màu của `me`; +1: đúng màu của `other`; 0: không biết.
    fn look_against(&self, me: usize, other: usize, d: &Detection) -> f32 {
        let (Some(sep), Some(l)) = (self.looks_apart(me, other), d.look) else { return 0.0 };
        let (m, o) = (self.slots[me].look.unwrap(), self.slots[other].look.unwrap());
        ((look_dist(&l, &m) - look_dist(&l, &o)) / sep).clamp(-1.0, 1.0)
    }

    /// Học màu áo khi người đó đứng riêng (không lẫn màu người bên cạnh).
    fn learn_looks(&mut self, assigned: &[Option<usize>], dets: &[Detection], dt: f64) {
        for s in 0..self.slots.len() {
            let Some(d) = assigned[s] else { continue };
            let Some(l) = dets[d].look else { continue };
            let alone = (0..self.slots.len()).filter(|&o| o != s && self.slots[o].side == self.slots[s].side).all(|o| {
                let p = assigned[o].map_or(self.slots[o].last, |d| dets[d].foot);
                p.dist(dets[d].foot) > 1.2 && self.look_against(s, o, &dets[d]) < 0.3
            });
            if !alone {
                continue;
            }
            let slot = &mut self.slots[s];
            slot.look_n = slot.look_n.saturating_add(1);
            // Trung bình cộng lúc đầu, rồi trôi chậm (20 giây) theo ánh sáng.
            let k = (1.0 / slot.look_n as f32).max((dt / 20.0) as f32);
            slot.look = Some(slot.look.map_or(l, |m| std::array::from_fn(|c| m[c] + (l[c] - m[c]) * k)));
        }
    }

    fn predict(&self, s: &Slot, t: f64) -> Point2 {
        let k = (t - s.last_t).clamp(0.0, 0.3); // chỉ ngoại suy ngắn hạn
        Point2::new(s.last.x + s.vel.0 * k, s.last.y + s.vel.1 * k)
    }

    /// Tìm phép ghép slot↔detection có tổng chi phí nhỏ nhất (số lượng nhỏ nên vét cạn).
    /// Chi phí là -log của xác suất: người mất dấu càng lâu thì vị trí càng rộng, và vì vậy ghép
    /// với người đó cũng càng kém chắc chắn (số hạng `2 ln σ`) — nếu không, người vừa bị che sẽ
    /// giành mất ID của đồng đội đang đứng yên.
    fn best_assignment(&self, t: f64, slots: &[usize], cand: &[usize], dets: &[Detection]) -> Vec<Option<usize>> {
        const MISSING: f64 = 40.0;
        let cost: Vec<Vec<Option<f64>>> = slots
            .iter()
            .map(|&s| {
                let slot = &self.slots[s];
                let (p, dt) = (self.predict(slot, t), (t - slot.last_t).max(0.0));
                let gate = self.cfg.base_gate_m + self.cfg.max_speed_mps * dt;
                let sigma = (0.2 + 2.0 * dt).min(3.0);
                cand.iter()
                    .map(|&d| {
                        let dist = p.dist(dets[d].foot);
                        let look: f32 = slots.iter().filter(|&&o| o != s).map(|&o| 1.0 + self.look_against(s, o, &dets[d])).sum();
                        (dist <= gate).then(|| (dist / sigma).powi(2) / 2.0 + 2.0 * (sigma / 0.2).ln() + 3.0 * look as f64)
                    })
                    .collect()
            })
            .collect();
        let mut best = (f64::INFINITY, vec![None; slots.len()]);
        let mut cur = vec![None; slots.len()];
        fn rec(k: usize, sum: f64, cost: &[Vec<Option<f64>>], cur: &mut Vec<Option<usize>>, best: &mut (f64, Vec<Option<usize>>)) {
            if sum >= best.0 {
                return;
            }
            if k == cost.len() {
                *best = (sum, cur.clone());
                return;
            }
            for (d, c) in cost[k].iter().enumerate() {
                if let Some(c) = c.filter(|_| !cur.contains(&Some(d))) {
                    cur[k] = Some(d);
                    rec(k + 1, sum + c, cost, cur, best);
                    cur[k] = None;
                }
            }
            // Bỏ trống slot này (người bị che/khuất).
            rec(k + 1, sum + MISSING, cost, cur, best);
        }
        rec(0, 0.0, &cost, &mut cur, &mut best);
        best.1.into_iter().map(|d| d.map(|d| cand[d])).collect()
    }
}

fn look_dist(a: &Look, b: &Look) -> f32 {
    (a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum::<f32>() / a.len() as f32).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn det(x: f64, y: f64) -> Detection {
        Detection { foot: Point2::new(x, y), score: 0.9, look: None }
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

    /// Lỗi cũ: ai có điểm nhận diện cao nhất lúc đầu thì chiếm chỗ, kể cả người ngồi cạnh sân
    /// (cách vạch dưới 1.2 m); người chơi thật không bao giờ được theo dõi.
    #[test]
    fn bystander_next_to_court_does_not_take_the_player_slot() {
        let mut tr = Tracker::new(Config::default());
        let sitting = Detection { foot: Point2::new(-0.9, 3.0), score: 0.95, look: None };
        for i in 0..150 {
            let t = i as f64 / 15.0;
            let player = Detection { foot: Point2::new(3.0 + t.sin(), 3.0), score: 0.8, look: None };
            let a = tr.update(t, &[sitting, player]);
            assert_eq!(a, vec![Some(1)], "giây {t:.1}");
        }
    }

    /// Người bước ra nghỉ cạnh sân, người khác vào thay: theo người trong sân.
    #[test]
    fn slot_moves_to_the_person_on_court_when_the_old_one_sits_out() {
        let mut tr = Tracker::new(Config::default());
        let mut last = None;
        for i in 0..150 {
            let t = i as f64 / 15.0;
            let out = det((2.0 - t).max(-0.9), 3.0); // đi ra ngoài trong 3 giây đầu rồi đứng đó
            let mut d = vec![out];
            if t > 4.0 {
                d.push(det(3.0, 2.0));
            }
            last = tr.update(t, &d)[0];
        }
        assert_eq!(last, Some(1));
        assert_eq!(tr.slots.len(), 1);
    }

    /// Hai người cùng nửa sân chạy ngẫu nhiên 10 phút; ai ở sau bị người trước che (gần nhau theo
    /// chiều ngang) thì không thấy. Đếm số lần ID bị đổi và số khung gán nhầm người.
    fn doubles_match(fps: f64, seed: u32, tell_apart: bool) -> (usize, f64, u32) {
        let mut seed = seed;
        let mut rnd = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f64 / (1u32 << 24) as f64
        };
        let mut tr = Tracker::new(Config { players_per_side: 2, ..Config::default() });
        let mut pos = [Point2::new(1.5, 2.0), Point2::new(4.5, 4.0)];
        let mut goal = pos;
        let mut speed = [3.0; 2];
        let shirt = [[0.8, 0.2, 0.2, 0.1, 0.1, 0.1f32], if tell_apart { [0.9, 0.9, 0.9, 0.1, 0.1, 0.1] } else { [0.8, 0.2, 0.2, 0.1, 0.1, 0.1] }];
        // who[slot] = người thật mà slot đang theo.
        let (mut who, mut swaps, mut wrong, mut seen) = ([0usize, 1], 0, 0usize, 0usize);
        for i in 0..(600.0 * fps) as usize {
            for k in 0..2 {
                if pos[k].dist(goal[k]) < 0.1 {
                    goal[k] = Point2::new(0.5 + rnd() * 5.1, 0.5 + rnd() * 5.8);
                    speed[k] = 1.0 + rnd() * 3.5;
                }
                let d = pos[k].dist(goal[k]);
                let step = (speed[k] / fps).min(d) / d.max(1e-9);
                pos[k] = Point2::new(pos[k].x + (goal[k].x - pos[k].x) * step, pos[k].y + (goal[k].y - pos[k].y) * step);
            }
            let hidden = ((pos[0].x - pos[1].x).abs() < 0.45).then(|| if pos[0].y > pos[1].y { 0 } else { 1 });
            let mut dets = vec![];
            let mut real = vec![];
            for k in 0..2 {
                if i == 0 || hidden != Some(k) {
                    let p = Point2::new(pos[k].x + (rnd() - 0.5) * 0.2, pos[k].y + (rnd() - 0.5) * 0.2);
                    dets.push(Detection { foot: p, score: 0.9, look: Some(shirt[k].map(|c| c + (rnd() as f32 - 0.5) * 0.16)) });
                    real.push(k);
                }
            }
            for (s, a) in tr.update(i as f64 / fps, &dets).into_iter().enumerate() {
                if let Some(d) = a {
                    seen += 1;
                    wrong += (real[d] != s) as usize;
                    if hidden.is_none() && who[s] != real[d] {
                        who[s] = real[d];
                        swaps += 1;
                    }
                }
            }
        }
        (swaps, wrong as f64 / seen as f64, tr.uncertain_ids[0])
    }

    /// Bản cũ (chỉ ghép theo khoảng cách): khoảng 180 lần đổi ID trong 10 phút, một nửa số khung
    /// gán nhầm người, dù áo khác nhau.
    #[test]
    fn doubles_partners_with_different_shirts_keep_their_ids() {
        for (fps, seed) in [(15.0, 7919), (15.0, 23757), (60.0, 7919), (60.0, 23757)] {
            let (swaps, wrong, unsure) = doubles_match(fps, seed, true);
            assert!(wrong < 0.01 && swaps <= 8, "{fps} fps: {swaps} lần đổi, nhầm {:.1}%", wrong * 100.0);
            assert_eq!(unsure, 0);
        }
    }

    /// Áo giống hệt nhau thì không cách nào chắc chắn: phải nói ra thay vì im lặng.
    #[test]
    fn doubles_partners_in_same_kit_are_reported_as_uncertain() {
        let (swaps, _, unsure) = doubles_match(15.0, 7919, false);
        assert!(swaps > 0 && unsure as usize >= swaps, "{swaps} lần đổi, báo {unsure}");
    }
}
