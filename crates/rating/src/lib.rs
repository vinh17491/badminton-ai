//! ELO cho cầu lông, xếp hạng riêng đánh đơn và đánh đôi.
//!
//! - ELO chỉ phản ánh KẾT QUẢ thi đấu đã được xác nhận, không cộng vì "đánh đẹp".
//! - Người mới (provisional) có hệ số K lớn hơn để nhanh về đúng trình độ.
//! - Đánh đôi: mỗi người có rating đôi riêng. Rating đội = trung bình hai người,
//!   mỗi người được cộng/trừ theo K của chính mình.
//! - Biên độ thắng (tỷ số) có thể nhân thêm hệ số nhỏ, mặc định tắt.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EloConfig {
    pub initial: f64,
    /// K cho người còn trong giai đoạn xếp hạng ban đầu.
    pub k_provisional: f64,
    /// K sau giai đoạn xếp hạng.
    pub k_established: f64,
    /// Số trận để thoát trạng thái provisional.
    pub provisional_games: u32,
    /// Bật hệ số theo cách biệt điểm số (0 = tắt).
    pub margin_weight: f64,
    /// Rating không được xuống thấp hơn.
    pub floor: f64,
}

impl Default for EloConfig {
    fn default() -> Self {
        Self {
            initial: 1200.0,
            k_provisional: 40.0,
            k_established: 24.0,
            provisional_games: 10,
            margin_weight: 0.0,
            floor: 100.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rating {
    pub value: f64,
    pub games: u32,
}

impl Rating {
    pub fn new(cfg: &EloConfig) -> Self {
        Self { value: cfg.initial, games: 0 }
    }
    pub fn is_provisional(&self, cfg: &EloConfig) -> bool {
        self.games < cfg.provisional_games
    }
    fn k(&self, cfg: &EloConfig) -> f64 {
        if self.is_provisional(cfg) { cfg.k_provisional } else { cfg.k_established }
    }
}

/// Mỗi người có hai bảng xếp hạng độc lập.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PlayerRatings {
    pub singles: Rating,
    pub doubles: Rating,
}

impl PlayerRatings {
    pub fn new(cfg: &EloConfig) -> Self {
        Self { singles: Rating::new(cfg), doubles: Rating::new(cfg) }
    }
}

/// Tổng số game (ván) mỗi bên thắng, dùng cho hệ số cách biệt nếu bật.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchResult {
    pub games_a: u8,
    pub games_b: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RatingError {
    /// Kết quả chưa có bên thắng (hoà số ván) — cầu lông không có hoà.
    NoWinner,
}

/// Xác suất kỳ vọng bên A thắng.
pub fn expected(ra: f64, rb: f64) -> f64 {
    1.0 / (1.0 + 10f64.powf((rb - ra) / 400.0))
}

fn outcome(res: MatchResult, cfg: &EloConfig) -> Result<(f64, f64), RatingError> {
    if res.games_a == res.games_b {
        return Err(RatingError::NoWinner);
    }
    let s_a = if res.games_a > res.games_b { 1.0 } else { 0.0 };
    // 2-0 mạnh hơn 2-1 một chút nếu bật margin_weight.
    let total = (res.games_a + res.games_b) as f64;
    let margin = (res.games_a as f64 - res.games_b as f64).abs() / total;
    Ok((s_a, 1.0 + cfg.margin_weight * margin))
}

fn update(r: Rating, exp: f64, score: f64, mult: f64, cfg: &EloConfig) -> (Rating, f64) {
    let delta = r.k(cfg) * mult * (score - exp);
    let value = (r.value + delta).max(cfg.floor);
    (Rating { value, games: r.games + 1 }, value - r.value)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub before: f64,
    pub after: f64,
    pub delta: f64,
}

/// Cập nhật rating ĐƠN sau một trận đã xác nhận.
pub fn apply_singles(
    a: &mut PlayerRatings,
    b: &mut PlayerRatings,
    res: MatchResult,
    cfg: &EloConfig,
) -> Result<(Change, Change), RatingError> {
    let (s_a, mult) = outcome(res, cfg)?;
    let e_a = expected(a.singles.value, b.singles.value);
    let (ba, bb) = (a.singles.value, b.singles.value);
    let (na, da) = update(a.singles, e_a, s_a, mult, cfg);
    let (nb, db) = update(b.singles, 1.0 - e_a, 1.0 - s_a, mult, cfg);
    a.singles = na;
    b.singles = nb;
    Ok((
        Change { before: ba, after: na.value, delta: da },
        Change { before: bb, after: nb.value, delta: db },
    ))
}

/// Cập nhật rating ĐÔI. Trả về thay đổi của [a1, a2, b1, b2].
pub fn apply_doubles(
    team_a: [&mut PlayerRatings; 2],
    team_b: [&mut PlayerRatings; 2],
    res: MatchResult,
    cfg: &EloConfig,
) -> Result<[Change; 4], RatingError> {
    let (s_a, mult) = outcome(res, cfg)?;
    let ra = (team_a[0].doubles.value + team_a[1].doubles.value) / 2.0;
    let rb = (team_b[0].doubles.value + team_b[1].doubles.value) / 2.0;
    let e_a = expected(ra, rb);
    let mut out = Vec::with_capacity(4);
    for (p, exp, score) in team_a
        .into_iter()
        .map(|p| (p, e_a, s_a))
        .chain(team_b.into_iter().map(|p| (p, 1.0 - e_a, 1.0 - s_a)))
    {
        let before = p.doubles.value;
        let (n, d) = update(p.doubles, exp, score, mult, cfg);
        p.doubles = n;
        out.push(Change { before, after: n.value, delta: d });
    }
    Ok(out.try_into().unwrap())
}

/// Hạng (tier) theo ngưỡng cấu hình được — chưa cố định vì chưa có dữ liệu cộng đồng.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tier {
    pub name: String,
    pub min_rating: f64,
}

pub fn default_tiers() -> Vec<Tier> {
    [
        ("Beginner", 0.0),
        ("Bronze", 1100.0),
        ("Silver", 1250.0),
        ("Gold", 1400.0),
        ("Platinum", 1550.0),
        ("Diamond", 1700.0),
        ("Master", 1850.0),
        ("Grandmaster", 2000.0),
    ]
    .into_iter()
    .map(|(n, m)| Tier { name: n.to_string(), min_rating: m })
    .collect()
}

/// Tìm hạng cho rating; người còn provisional thì trả `None` (đang xếp hạng).
pub fn tier_for<'a>(r: &Rating, tiers: &'a [Tier], cfg: &EloConfig) -> Option<&'a Tier> {
    if r.is_provisional(cfg) {
        return None;
    }
    tiers.iter().rev().find(|t| r.value >= t.min_rating)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rated(v: f64, games: u32) -> PlayerRatings {
        let r = Rating { value: v, games };
        PlayerRatings { singles: r, doubles: r }
    }
    const WIN_A: MatchResult = MatchResult { games_a: 2, games_b: 0 };
    const WIN_B: MatchResult = MatchResult { games_a: 1, games_b: 2 };

    #[test]
    fn equal_players_zero_sum() {
        let cfg = EloConfig::default();
        let (mut a, mut b) = (rated(1500.0, 20), rated(1500.0, 20));
        let (ca, cb) = apply_singles(&mut a, &mut b, WIN_A, &cfg).unwrap();
        assert!((ca.delta - 12.0).abs() < 1e-9);
        assert!((ca.delta + cb.delta).abs() < 1e-9);
        assert_eq!(a.singles.games, 21);
        // Rating đôi không bị đụng tới.
        assert_eq!(a.doubles.value, 1500.0);
    }

    #[test]
    fn upset_gains_more_than_expected_win() {
        let cfg = EloConfig::default();
        let (mut weak, mut strong) = (rated(1300.0, 20), rated(1700.0, 20));
        let (up, _) = apply_singles(&mut weak, &mut strong, WIN_A, &cfg).unwrap();
        let (mut weak2, mut strong2) = (rated(1300.0, 20), rated(1700.0, 20));
        let (_, exp_win) = apply_singles(&mut weak2, &mut strong2, WIN_B, &cfg).unwrap();
        assert!(up.delta > exp_win.delta);
        // Thua người yếu hơn mất nhiều hơn thua người mạnh hơn.
        assert!(strong.singles.value < 1700.0 - 20.0);
    }

    #[test]
    fn provisional_moves_faster_and_has_no_tier() {
        let cfg = EloConfig::default();
        let (mut newbie, mut vet) = (rated(1200.0, 0), rated(1200.0, 50));
        let (cn, cv) = apply_singles(&mut newbie, &mut vet, WIN_A, &cfg).unwrap();
        assert!(cn.delta.abs() > cv.delta.abs());
        assert!(tier_for(&newbie.singles, &default_tiers(), &cfg).is_none());
        assert_eq!(tier_for(&vet.singles, &default_tiers(), &cfg).unwrap().name, "Bronze");
    }

    #[test]
    fn doubles_uses_team_average() {
        let cfg = EloConfig::default();
        let (mut a1, mut a2) = (rated(1600.0, 20), rated(1400.0, 20));
        let (mut b1, mut b2) = (rated(1500.0, 20), rated(1500.0, 20));
        let ch = apply_doubles([&mut a1, &mut a2], [&mut b1, &mut b2], WIN_A, &cfg).unwrap();
        // Đội trung bình bằng nhau → mỗi người +12 / -12.
        for c in &ch[..2] {
            assert!((c.delta - 12.0).abs() < 1e-9);
        }
        for c in &ch[2..] {
            assert!((c.delta + 12.0).abs() < 1e-9);
        }
        assert_eq!(a1.singles.value, 1600.0);
    }

    #[test]
    fn draw_is_rejected() {
        let cfg = EloConfig::default();
        let (mut a, mut b) = (rated(1500.0, 0), rated(1500.0, 0));
        let r = apply_singles(&mut a, &mut b, MatchResult { games_a: 1, games_b: 1 }, &cfg);
        assert_eq!(r, Err(RatingError::NoWinner));
        assert_eq!(a.singles.games, 0);
    }
}
