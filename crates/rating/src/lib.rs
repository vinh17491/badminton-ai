//! ELO cho cầu lông — **số nguyên, tính tất định**.
//!
//! Mọi máy (điện thoại ARM, laptop x86) phải ra kết quả GIỐNG HỆT nhau, vì bạn bè tự kiểm
//! tra lại sổ ELO của nhau (xem docs/LOCAL_FIRST.md 10.4, 11.1). Vì vậy:
//! - rating là `i32`,
//! - xác suất kỳ vọng lấy từ bảng tra cố định + nội suy tuyến tính bằng số nguyên,
//! - mọi tham số nằm trong [`Ruleset`] có số phiên bản.
//!
//! ELO chỉ phản ánh KẾT QUẢ thi đấu đã được tất cả người chơi xác nhận.

use serde::{Deserialize, Serialize};

/// Bộ luật xếp hạng. Mỗi trận ghi `version` của bộ luật đã dùng.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ruleset {
    pub version: u32,
    pub initial: i32,
    pub k_provisional: i32,
    pub k_established: i32,
    pub provisional_games: u32,
    pub floor: i32,
    pub tiers: Vec<Tier>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tier {
    pub name: String,
    pub min_rating: i32,
}

impl Ruleset {
    /// Bộ luật v1 — cố định vĩnh viễn. Đổi luật = tạo v2, KHÔNG sửa v1.
    pub fn v1() -> Self {
        let tiers = [
            ("Beginner", i32::MIN),
            ("Bronze", 1100),
            ("Silver", 1250),
            ("Gold", 1400),
            ("Platinum", 1550),
            ("Diamond", 1700),
            ("Master", 1850),
            ("Grandmaster", 2000),
        ]
        .into_iter()
        .map(|(n, m)| Tier { name: n.into(), min_rating: m })
        .collect();
        Self { version: 1, initial: 1200, k_provisional: 40, k_established: 24, provisional_games: 10, floor: 100, tiers }
    }

    pub fn by_version(v: u32) -> Option<Self> {
        match v {
            1 => Some(Self::v1()),
            _ => None,
        }
    }

    pub fn k(&self, games_before: u32) -> i32 {
        if games_before < self.provisional_games { self.k_provisional } else { self.k_established }
    }

    /// Hạng của một rating; `None` khi còn trong giai đoạn xếp hạng ban đầu.
    pub fn tier(&self, rating: i32, games: u32) -> Option<&Tier> {
        if games < self.provisional_games {
            return None;
        }
        self.tiers.iter().rev().find(|t| rating >= t.min_rating)
    }
}

/// E(d) × 10000 với d = 0, 10, 20, …, 800 (chênh lệch rating có lợi).
/// Tính một lần bằng 10000 / (1 + 10^(-d/400)) rồi làm tròn; KHÔNG tính lại lúc chạy.
const EXPECTED_TABLE: [i32; 81] = [
    5000, 5144, 5288, 5431, 5573, 5715, 5855, 5994, 6131, 6267, 6401, 6532, 6661, 6788, 6912, 7034, 7153, 7268,
    7381, 7491, 7597, 7701, 7801, 7898, 7992, 8083, 8171, 8255, 8337, 8415, 8490, 8563, 8632, 8698, 8762, 8823,
    8882, 8938, 8991, 9042, 9091, 9137, 9182, 9224, 9264, 9302, 9339, 9374, 9406, 9438, 9468, 9496, 9523, 9548,
    9572, 9595, 9617, 9638, 9657, 9676, 9693, 9710, 9726, 9741, 9755, 9768, 9781, 9793, 9804, 9815, 9825, 9835,
    9844, 9853, 9861, 9868, 9876, 9883, 9889, 9895, 9901,
];

/// Xác suất kỳ vọng bên có rating `ra` thắng bên `rb`, theo phần vạn (0..=10000).
pub fn expected_bp(ra: i32, rb: i32) -> i32 {
    let d = (ra as i64 - rb as i64).clamp(-800, 800) as i32;
    let ad = d.abs();
    let (i, r) = ((ad / 10) as usize, ad % 10);
    let e = if i >= 80 {
        EXPECTED_TABLE[80]
    } else {
        let (lo, hi) = (EXPECTED_TABLE[i], EXPECTED_TABLE[i + 1]);
        lo + div_round((hi - lo) as i64 * r as i64, 10) as i32
    };
    if d >= 0 { e } else { 10000 - e }
}

/// Chia làm tròn nửa ra xa số 0 — tất định, không phụ thuộc phần cứng.
fn div_round(n: i64, d: i64) -> i64 {
    let q = n / d;
    let r = n % d;
    if 2 * r.abs() >= d.abs() { q + n.signum() * d.signum() } else { q }
}

/// Thay đổi rating cho một người: K × (kết quả − kỳ vọng).
pub fn delta(k: i32, won: bool, expected_bp: i32) -> i32 {
    let s = if won { 10000 } else { 0 };
    div_round(k as i64 * (s - expected_bp) as i64, 10000) as i32
}

/// Một người trong trận: rating và số trận TRƯỚC trận này (lấy từ mắt xích cuối sổ ELO của họ).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub rating: i32,
    pub games: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub before: i32,
    pub after: i32,
    pub delta: i32,
}

/// Tính thay đổi cho trận có 2 đội (mỗi đội 1 hoặc 2 người). `team_a_won` từ kết quả đã xác nhận.
/// Rating đội = trung bình cộng (làm tròn xuống) của các thành viên.
pub fn settle(rules: &Ruleset, team_a: &[Entry], team_b: &[Entry], team_a_won: bool) -> (Vec<Change>, Vec<Change>) {
    let avg = |t: &[Entry]| (t.iter().map(|e| e.rating as i64).sum::<i64>().div_euclid(t.len() as i64)) as i32;
    let (ra, rb) = (avg(team_a), avg(team_b));
    let ea = expected_bp(ra, rb);
    let eb = 10000 - ea;
    let apply = |t: &[Entry], e: i32, won: bool| -> Vec<Change> {
        t.iter()
            .map(|p| {
                let d = delta(rules.k(p.games), won, e);
                let after = (p.rating + d).max(rules.floor);
                Change { before: p.rating, after, delta: after - p.rating }
            })
            .collect()
    };
    (apply(team_a, ea, team_a_won), apply(team_b, eb, !team_a_won))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(r: i32, g: u32) -> Entry {
        Entry { rating: r, games: g }
    }

    #[test]
    fn table_matches_formula_and_is_symmetric() {
        for d in (-800..=800).step_by(7) {
            let exact = 10000.0 / (1.0 + 10f64.powf(-(d as f64) / 400.0));
            let got = expected_bp(1500 + d, 1500);
            assert!((got as f64 - exact).abs() <= 1.5, "d={d} got={got} exact={exact}");
            assert_eq!(expected_bp(1500 + d, 1500) + expected_bp(1500, 1500 + d), 10000);
        }
        assert_eq!(expected_bp(3000, 100), 9901);
    }

    #[test]
    fn equal_players_plus_minus_12() {
        let r = Ruleset::v1();
        let (a, b) = settle(&r, &[e(1500, 20)], &[e(1500, 20)], true);
        assert_eq!(a[0], Change { before: 1500, after: 1512, delta: 12 });
        assert_eq!(b[0], Change { before: 1500, after: 1488, delta: -12 });
    }

    #[test]
    fn upset_gains_more_and_strong_loses_more() {
        let r = Ruleset::v1();
        let (up, down) = settle(&r, &[e(1300, 20)], &[e(1700, 20)], true);
        let (exp_l, exp_w) = settle(&r, &[e(1300, 20)], &[e(1700, 20)], false);
        assert!(up[0].delta > exp_w[0].delta);
        assert_eq!(up[0].delta, 22);
        assert_eq!(down[0].delta, -22);
        assert_eq!(exp_l[0].delta, -2);
    }

    #[test]
    fn provisional_k_and_no_tier() {
        let r = Ruleset::v1();
        let (a, b) = settle(&r, &[e(1200, 0)], &[e(1200, 50)], true);
        assert_eq!(a[0].delta, 20);
        assert_eq!(b[0].delta, -12);
        assert!(r.tier(1220, 1).is_none());
        assert_eq!(r.tier(1188, 51).unwrap().name, "Bronze");
        assert_eq!(r.tier(50, 51).unwrap().name, "Beginner");
    }

    #[test]
    fn doubles_team_average_each_own_k() {
        let r = Ruleset::v1();
        let (a, b) = settle(&r, &[e(1600, 20), e(1400, 3)], &[e(1500, 20), e(1500, 20)], true);
        assert_eq!(a.iter().map(|c| c.delta).collect::<Vec<_>>(), vec![12, 20]);
        assert_eq!(b.iter().map(|c| c.delta).collect::<Vec<_>>(), vec![-12, -12]);
    }

    #[test]
    fn floor_is_respected() {
        let r = Ruleset::v1();
        let (_, b) = settle(&r, &[e(100, 0)], &[e(105, 0)], true);
        assert_eq!(b[0].after, 100);
    }

    #[test]
    fn rounding_is_half_away_from_zero() {
        assert_eq!(div_round(5, 10), 1);
        assert_eq!(div_round(-5, 10), -1);
        assert_eq!(div_round(4, 10), 0);
        assert_eq!(div_round(-14, 10), -1);
    }
}
