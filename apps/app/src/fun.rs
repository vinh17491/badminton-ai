//! Phần "sống động" (D22): kình địch, nhiệm vụ tuần, mùa tháng, lên hạng, thẻ khoe, âm thanh.
//! Tất cả suy ra từ các trận đã có kết quả có sẵn trên máy; không thêm sự kiện, không đụng tới ELO.

use crate::card::{Bg, REAL_AXES, SELF_AXES, overall, photo, tally};
use crate::game::{Form, Ic, TIERS, TierBadge, stats, tier_ix, won};
use crate::{Ctx, Screen, backend, ctx, fmt};
use badminton_core::AccountId;
use badminton_core::state::{Match, Phase, State};
use dioxus::prelude::*;
use scoring::{Kind, Team};
use std::collections::BTreeSet;

// ───────────────────────── Lịch ─────────────────────────

/// Ngày theo giờ Việt Nam (cố định UTC+7 để mọi máy cùng một mốc tuần, tháng).
fn day(ms: u64) -> u64 {
    (ms + 7 * 3_600_000) / 86_400_000
}

/// Tuần thứ mấy, bắt đầu từ thứ Hai.
pub fn week(ms: u64) -> u64 {
    (day(ms) + 3) / 7
}

/// (năm, tháng) dương lịch.
pub fn month(ms: u64) -> (u64, u64) {
    let z = day(ms) + 719_468;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mp = (5 * (doe - (365 * yoe + yoe / 4 - yoe / 100)) + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + z / 146_097 * 400 + u64::from(m <= 2), m)
}

// ───────────────────────── Đối đầu ─────────────────────────

#[derive(Default, Debug, Clone, PartialEq)]
pub struct Duel {
    /// Kết quả của `a` khi gặp `b`, mới nhất trước.
    pub against: Vec<bool>,
    /// Kết quả khi hai người chung đội, mới nhất trước.
    pub together: Vec<bool>,
}

impl Duel {
    pub fn score(&self) -> (usize, usize) {
        let w = self.against.iter().filter(|x| **x).count();
        (w, self.against.len() - w)
    }
}

/// `list` là các trận mới → cũ (`State::feed`).
pub fn duel(list: &[&Match], a: &AccountId, b: &AccountId) -> Duel {
    let mut d = Duel::default();
    for m in list {
        let Some(t) = &m.teams else { continue };
        let (Some(w), Some(ta), Some(tb)) = (won(m, a), t.team_of(a), t.team_of(b)) else { continue };
        if ta == tb { d.together.push(w) } else { d.against.push(w) }
    }
    d
}

/// Kình địch: người gặp nhiều nhất (từ 3 trận), bằng nhau thì chọn cặp sát nút hơn.
pub fn rival(st: &State, me: &AccountId) -> Option<(AccountId, Duel)> {
    let list = st.feed(me);
    st.friends_of(me)
        .into_iter()
        .map(|p| (p, duel(&list, me, &p)))
        .filter(|(_, d)| d.against.len() >= 3)
        .max_by_key(|(_, d)| {
            let (w, l) = d.score();
            (d.against.len(), std::cmp::Reverse(w.abs_diff(l)))
        })
}

// ───────────────────────── Số liệu nhóm ─────────────────────────

/// Một cặp đánh đôi chung đội.
#[derive(Debug, Clone, PartialEq)]
pub struct Pair {
    pub who: [AccountId; 2],
    pub wins: usize,
    pub total: usize,
}

/// Các cặp trong `people` đã chung đội từ 2 trận, tỉ lệ thắng cao trước, bằng nhau thì cặp đánh nhiều hơn.
pub fn pairs(list: &[&Match], people: &[AccountId]) -> Vec<Pair> {
    let mut v: Vec<Pair> = Vec::new();
    for m in list {
        let Some(t) = &m.teams else { continue };
        for team in [&t.a, &t.b] {
            let &[x, y] = &team[..] else { continue };
            let Some(win) = won(m, &x) else { continue };
            if !people.contains(&x) || !people.contains(&y) {
                continue;
            }
            let who = if x < y { [x, y] } else { [y, x] };
            let i = v.iter().position(|p| p.who == who).unwrap_or_else(|| { v.push(Pair { who, wins: 0, total: 0 }); v.len() - 1 });
            v[i].total += 1;
            v[i].wins += usize::from(win);
        }
    }
    v.retain(|p| p.total >= 2);
    v.sort_by(|a, b| (b.wins * a.total).cmp(&(a.wins * b.total)).then(b.total.cmp(&a.total)).then(a.who.cmp(&b.who)));
    v
}

/// ELO (đơn + đôi) được mất từ mốc `since` (ms).
pub fn gained(list: &[&Match], who: &AccountId, since: u64) -> i32 {
    list.iter().filter(|m| m.created_ms >= since).filter_map(|m| m.elo.get(who)).map(|l| l.delta).sum()
}

/// Bảng xếp hạng: người đã đánh trận xếp hạng loại này, và người chưa đánh trận nào.
/// Điểm khởi đầu không phải thành tích nên người chưa đánh không được chiếm chỗ.
pub fn ladder(st: &State, me: &AccountId, kind: Kind) -> (Vec<(AccountId, i32, u32)>, Vec<AccountId>) {
    let (on, off): (Vec<_>, Vec<_>) = st.leaderboard(me, kind, &rating::Ruleset::v1()).into_iter().partition(|x| x.2 > 0);
    (on, off.into_iter().map(|x| x.0).collect())
}

/// Mục tiêu kế tiếp trên bảng xếp hạng.
#[derive(Debug, Clone, PartialEq)]
pub struct Chase {
    pub place: usize,
    /// Người ngay trên mình; đang đứng đầu thì là người thứ hai.
    pub other: AccountId,
    pub gap: i32,
    /// Đánh đơn thắng thẳng người đó một trận: (mình được, họ mất).
    pub win: (i32, i32),
}

impl Chase {
    /// Một trận thắng đã đủ vượt chưa.
    pub fn enough(&self) -> bool {
        self.win.0 - self.win.1 > self.gap
    }
}

pub fn chase(board: &[(AccountId, i32, u32)], me: &AccountId) -> Option<Chase> {
    let i = board.iter().position(|x| x.0 == *me)?;
    let o = board.get(if i == 0 { 1 } else { i - 1 })?;
    let e = |x: &(AccountId, i32, u32)| rating::Entry { rating: x.1, games: x.2 };
    let (a, b) = rating::settle(&rating::Ruleset::v1(), &[e(&board[i])], &[e(o)], true);
    Some(Chase { place: i + 1, other: o.0, gap: (board[i].1 - o.1).abs(), win: (a[0].delta, b[0].delta) })
}

// ───────────────────────── Dự đoán, xếp cặp ─────────────────────────

/// Các cách chia đội. Người đầu luôn ở đội A, cùng thứ tự với màn Xếp đội.
pub fn splits(p: &[AccountId]) -> Vec<(Vec<AccountId>, Vec<AccountId>)> {
    match *p {
        [a, b] => vec![(vec![a], vec![b])],
        [a, b, c, d] => vec![(vec![a, b], vec![c, d]), (vec![a, c], vec![b, d]), (vec![a, d], vec![b, c])],
        _ => vec![],
    }
}

/// Cơ hội thắng của đội A theo ELO (%), cùng công thức với màn đối đầu (`game::odds`), và điểm
/// (được khi thắng, mất khi thua) của người đầu đội A.
pub fn chance(st: &State, kind: Kind, a: &[AccountId], b: &[AccountId]) -> (i32, (i32, i32)) {
    let rules = rating::Ruleset::v1();
    let e = |v: &[AccountId]| v.iter().map(|p| { let h = st.head(p, kind, &rules); rating::Entry { rating: h.rating, games: h.games } }).collect::<Vec<_>>();
    let (ea, eb) = (e(a), e(b));
    let avg = |v: &[rating::Entry]| v.iter().map(|x| x.rating).sum::<i32>().div_euclid(v.len().max(1) as i32);
    let d = |win| rating::settle(&rules, &ea, &eb, win).0[0].delta;
    ((rating::expected_bp(avg(&ea), avg(&eb)) + 50) / 100, (d(true), d(false)))
}

/// Cách chia cân nhất trong `splits`.
pub fn fairest(st: &State, kind: Kind, p: &[AccountId]) -> usize {
    let off: Vec<i32> = splits(p).iter().map(|(a, b)| (chance(st, kind, a, b).0 - 50).abs()).collect();
    (0..off.len()).min_by_key(|i| off[*i]).unwrap_or(0)
}

/// Chọn giúp `need` người trong `pool` để cùng `seated` thành kèo cân nhất. Bằng nhau thì ưu tiên người ít trận.
pub fn suggest(st: &State, kind: Kind, seated: &[AccountId], pool: &[AccountId], need: usize) -> Option<Vec<AccountId>> {
    let rules = rating::Ruleset::v1();
    let mut pool: Vec<(u32, AccountId)> = pool.iter().map(|p| (st.head(p, kind, &rules).games, *p)).collect();
    pool.sort();
    pool.truncate(14); // 14 chọn 4 = 1001 nhóm, đủ nhẹ để tính ngay khi vẽ
    if need == 0 || pool.len() < need {
        return None;
    }
    let mut best: Option<((i32, u32), Vec<AccountId>)> = None;
    for mask in (0u32..1 << pool.len()).filter(|m| m.count_ones() as usize == need) {
        let pick: Vec<_> = (0..pool.len()).filter(|i| mask >> i & 1 == 1).map(|i| pool[i]).collect();
        let who: Vec<AccountId> = pick.iter().map(|x| x.1).collect();
        let all = [seated, &who[..]].concat();
        let Some(off) = splits(&all).iter().map(|(a, b)| (chance(st, kind, a, b).0 - 50).abs()).min() else { continue };
        let score = (off, pick.iter().map(|x| x.0).sum());
        if best.as_ref().is_none_or(|b| score < b.0) {
            best = Some((score, who));
        }
    }
    best.map(|b| b.1)
}

/// Ô kình địch ở sảnh. Chưa có thì cho biết còn thiếu mấy trận và ai đang gần nhất.
#[component]
pub fn RivalTile() -> Element {
    let c = ctx();
    let st = (c.st)();
    let Some(me) = backend::identity().map(|i| i.account()) else { return rsx! {} };
    let Some((p, d)) = rival(&st, &me) else {
        let list = st.feed(&me);
        let near = st.friends_of(&me).into_iter().map(|p| (duel(&list, &me, &p).against.len(), p)).max().filter(|x| x.0 > 0);
        return rsx! {
            div { class: "rival none",
                span { class: "half", Bg { k: backend::banner(&st, &me), clip: true } }
                span { class: "half blank", "?" }
                span { class: "rv-top", Ic { n: "fire" } "Kình địch" }
                span { class: "rv-wait",
                    if let Some((n, p)) = near { b { "{st.name(&p)}, {n}/3 trận" } "Gặp đủ 3 trận là thành kình địch" }
                    else { b { "Còn ẩn danh" } "Gặp cùng một người 3 trận là lộ diện" }
                }
            }
        };
    };
    let (w, l) = d.score();
    let word = match w.cmp(&l) {
        std::cmp::Ordering::Greater => "Bạn đang dẫn",
        std::cmp::Ordering::Less => "Đang chờ bạn gỡ",
        std::cmp::Ordering::Equal => "Bất phân thắng bại",
    };
    rsx! {
        button { class: "rival", onclick: move |_| c.go(Screen::Player(p)),
            span { class: "half", Bg { k: backend::banner(&st, &me), clip: true } }
            span { class: "half", Bg { k: backend::banner(&st, &p), clip: true } }
            span { class: "rv-top", Ic { n: "fire" } "Kình địch" }
            span { class: "rv-score", "{w}" i { ":" } "{l}" }
            span { class: "rv-name", "{st.name(&p)}" }
            span { class: "rv-word", "{word}" }
        }
    }
}

/// Thành tích giữa mình và người này, ở hồ sơ bạn.
#[component]
pub fn DuelCard(p: AccountId) -> Element {
    let st = (ctx().st)();
    let Some(me) = backend::identity().map(|i| i.account()) else { return rsx! {} };
    let d = duel(&st.feed(&me), &me, &p);
    let (w, l) = d.score();
    let pct = (w * 100).checked_div(w + l).unwrap_or(50);
    let pair = d.together.iter().filter(|x| **x).count();
    rsx! {
        div { class: "card duel",
            h3 { "Đối đầu với bạn" }
            if d.against.is_empty() { p { class: "muted small", "Hai bạn chưa gặp nhau trận nào." } }
            else {
                div { class: "duelrow",
                    span { b { "{w}" } small { "Bạn thắng" } }
                    Form { recent: d.against.clone() }
                    span { b { "{l}" } small { "{st.name(&p)} thắng" } }
                }
                div { class: "oddsbar", i { style: "width:{pct}%" } }
            }
            if !d.together.is_empty() { p { class: "small", "Đánh cặp cùng nhau: thắng {pair} trong {d.together.len()} trận." } }
        }
    }
}

/// Trang Bạn bè: mình gặp từng người ra sao, cặp ăn ý nhất, ai đang nóng.
#[component]
pub fn GroupBoard() -> Element {
    let c = ctx();
    let st = (c.st)();
    let Some(me) = backend::identity().map(|i| i.account()) else { return rsx! {} };
    let list = st.feed(&me);
    let mut people = st.friends_of(&me);
    if people.is_empty() {
        return rsx! {};
    }
    let mut duels: Vec<(AccountId, Duel)> = people.iter().map(|p| (*p, duel(&list, &me, p))).collect();
    duels.sort_by_key(|(_, d)| std::cmp::Reverse((d.against.len(), d.together.len())));
    let most = duels.iter().map(|(_, d)| { let s = d.score(); s.0.max(s.1) }).max().unwrap_or(0).max(1);
    let met = duels.iter().any(|x| !x.1.against.is_empty());
    people.push(me);
    // "Ăn ý" thì ít nhất phải thắng một nửa.
    let duo = pairs(&list, &people).into_iter().next().filter(|d| d.wins * 2 >= d.total);
    let runs: Vec<(i32, AccountId)> = people.iter().map(|p| (stats(&st, &me, p, None).streak, *p)).collect();
    let hot = runs.iter().max().copied().filter(|x| x.0 >= 2);
    let cold = runs.iter().min().copied().filter(|x| x.0 <= -2);
    let since = backend::now_ms().saturating_sub(7 * 86_400_000);
    rsx! {
        div { class: "crew",
            section { class: "card h2h",
                div { class: "h2h-head", h3 { "Bạn gặp từng người" } if met { span { class: "k-w", "Bạn thắng" } span { class: "k-l", "Họ thắng" } } }
                if !met { p { class: "muted small", "Bạn chưa đấu với ai trong nhóm. Trận đầu tiên sẽ mở bảng này." } }
                for (p, d) in duels {
                    {
                        let (w, l) = d.score();
                        let pair = d.together.iter().filter(|x| **x).count();
                        rsx! {
                            button { key: "{p}", class: "h2h-row", onclick: move |_| c.go(Screen::Player(p)),
                                crate::game::Who { p, size: 40 }
                                span { class: "h2h-name", b { "{st.name(&p)}" }
                                    small { if d.together.is_empty() { "Chưa đánh cặp" } else { "Đánh cặp: thắng {pair}/{d.together.len()}" } }
                                }
                                if d.against.is_empty() { span { class: "h2h-none", "Chưa gặp nhau" } }
                                else {
                                    span { class: "h2h-bar", "aria-label": "Bạn thắng {w}, {st.name(&p)} thắng {l}",
                                        i { class: "w", span { style: "width:{w * 100 / most}%" } } b { "{w}" } b { "{l}" } i { class: "l", span { style: "width:{l * 100 / most}%" } }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            section { class: "pairup",
                if let Some(d) = duo {
                    div { class: "duo-ph", for p in d.who { span { key: "{p}", Bg { k: backend::banner(&st, &p), clip: true } } } }
                    div { class: "duo-t",
                        small { Ic { n: "handshake" } "Cặp ăn ý nhất" }
                        b { "{fmt::names(&st, &d.who)}" }
                        span { "Thắng {d.wins} trong {d.total} trận đánh cặp" }
                    }
                } else {
                    div { class: "duo-ph one", span { Bg { k: "shida", clip: true } } }
                    div { class: "duo-t",
                        small { Ic { n: "handshake" } "Cặp ăn ý nhất" }
                        b { "Chưa có cặp nào" }
                        span { "Hai người cần chung đội từ 2 trận đôi và thắng ít nhất một nửa." }
                    }
                }
            }
            section { class: "heat",
                if let Some((n, p)) = hot {
                    button { class: "hot", onclick: move |_| c.go(Screen::Player(p)),
                        span { class: "heat-n", Ic { n: "fire" } "{n}" }
                        span { small { "Đang nóng" } b { "{st.name(&p)}" } span { "Thắng liền {n} trận, {signed(gained(&list, &p, since))} ELO trong 7 ngày" } }
                    }
                } else {
                    div { class: "hot", span { class: "heat-n", Ic { n: "fire" } } span { small { "Đang nóng" } b { "Chưa có ai" } span { "Thắng liền 2 trận là lên đây." } } }
                }
                if let Some((n, p)) = cold {
                    button { class: "cold", onclick: move |_| c.go(Screen::Player(p)),
                        span { class: "heat-n", "{-n}" }
                        span { small { "Cần một trận gỡ" } b { "{st.name(&p)}" } span { "Đang thua liền {-n} trận" } }
                    }
                }
            }
        }
    }
}

/// Mục tiêu kế tiếp của mình trên bảng xếp hạng.
#[component]
pub fn ChaseCard(kind: Kind) -> Element {
    let c = ctx();
    let st = (c.st)();
    let Some(me) = backend::identity().map(|i| i.account()) else { return rsx! {} };
    let (board, _) = ladder(&st, &me, kind);
    let name = fmt::kind(kind).to_lowercase();
    let Some(x) = chase(&board, &me) else {
        let alone = !board.is_empty() && board[0].0 == me;
        return rsx! {
            div { class: "chase",
                Bg { k: "arena", clip: true }
                small { Ic { n: "star" } "Mục tiêu của bạn" }
                b { if alone { "Đang chờ đối thủ" } else { "Vào bảng xếp hạng" } }
                p { if alone { "Bạn là người duy nhất đã đánh {name}." } else { "Đánh một trận {name} có xếp hạng là bạn có tên trên bảng." } }
                button { onclick: move |_| c.go(Screen::NewMatch), Ic { n: "play" } "Vào trận" }
            }
        };
    };
    let who = st.name(&x.other);
    let o = x.other;
    rsx! {
        div { class: "chase",
            Bg { k: backend::banner(&st, &o), clip: true }
            small { Ic { n: "star" } if x.place == 1 { "Bạn đang giữ ngôi đầu" } else { "Mục tiêu của bạn" } }
            b { if x.place == 1 { "Hơn {who} {x.gap} điểm" } else if x.gap == 0 { "Bằng điểm {who}" } else { "Vượt {who}: {x.gap} điểm" } }
            if kind == Kind::Singles {
                p {
                    "Thắng {who} một trận: bạn {signed(x.win.0)}, {who} {signed(x.win.1)}. "
                    if x.place > 1 { if x.enough() { "Đủ để vượt lên hạng {x.place - 1}." } else { "Sau trận đó còn cách {x.gap - x.win.0 + x.win.1} điểm." } }
                }
                button { onclick: move |_| crate::ui_social::challenge(c, o), Ic { n: "play" } "Đấu với {who}" }
            } else {
                p { if x.place == 1 { "Giữ phong độ ở các trận đôi tiếp theo." } else { "Thắng trận đôi có xếp hạng để rút ngắn khoảng cách." } }
                button { onclick: move |_| c.go(Screen::NewMatch), Ic { n: "play" } "Vào trận" }
            }
        }
    }
}

/// Ba khung thẻ và điều kiện mở, trên chính ảnh nền của mình.
#[component]
pub fn FrameShelf() -> Element {
    let st = (ctx().st)();
    let Some(me) = backend::identity().map(|i| i.account()) else { return rsx! {} };
    let weeks = full_weeks(&st.feed(&me), &me);
    let bg = backend::banner(&st, &me);
    let now = frame(weeks);
    rsx! {
        div { class: "frames",
            for (name, need) in [("Cơ bản", 0), ("Vàng", 1), ("Hoàng gia", 4)] {
                {
                    let f = frame(need);
                    rsx! {
                        div { key: "{name}", class: if weeks >= need { "frame open" } else { "frame" }, class: if f == now { "now" },
                            span { class: "minicard {f}", Bg { k: bg.clone() } if weeks < need { Ic { n: "lock" } } }
                            span { b { "Khung {name}" } small { if f == now { "Đang dùng" } else if weeks >= need { "Đã mở" } else { "{weeks}/{need} tuần đủ nhiệm vụ" } } }
                        }
                    }
                }
            }
        }
    }
}

// ───────────────────────── Bảng LED ─────────────────────────

/// Tin ngắn chạy trên bảng LED, chỉ lấy từ trận đã có (không bịa).
pub fn headlines(st: &State, me: &AccountId) -> Vec<String> {
    let list = st.feed(me);
    let rules = rating::Ruleset::v1();
    let mut v: Vec<String> = list
        .iter()
        .filter(|m| matches!(m.phase, Phase::Settled | Phase::Confirmed))
        .filter_map(|m| {
            let (t, r) = (m.teams.as_ref()?, m.result.as_ref()?);
            let (w, l) = if r.winner == Team::A { (&t.a, &t.b) } else { (&t.b, &t.a) };
            let (x, y) = (r.games.iter().filter(|g| g.0 > g.1).count(), r.games.iter().filter(|g| g.1 > g.0).count());
            Some(format!("{} thắng {} {}-{}", fmt::names(st, w), fmt::names(st, l), x.max(y), x.min(y)))
        })
        .take(5)
        .collect();
    let mut people = st.friends_of(me);
    people.push(*me);
    if let Some((n, p)) = people.iter().map(|p| (stats(st, me, p, None).streak, *p)).max().filter(|x| x.0 >= 2) {
        v.push(format!("{} đang thắng {n} trận liền", st.name(&p)));
    }
    for (k, name) in [(Kind::Singles, "đánh đơn"), (Kind::Doubles, "đánh đôi")] {
        if let Some((p, r, _)) = st.leaderboard(me, k, &rules).into_iter().find(|x| x.2 > 0) {
            v.push(format!("{} dẫn đầu {name}, {r} ELO", st.name(&p)));
        }
    }
    if v.is_empty() {
        v = vec!["Sân đã sẵn sàng".into(), "Vào trận để mở màn".into(), "Mười trận đầu để nhận hạng".into()];
    }
    v
}

// ───────────────────────── Nhiệm vụ tuần ─────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct Quest {
    pub name: &'static str,
    pub have: u32,
    pub need: u32,
}

impl Quest {
    pub fn done(&self) -> bool {
        self.have >= self.need
    }
}

/// Ba nhiệm vụ của tuần `w`; cả nhóm cùng đề, đổi luân phiên.
pub fn quests(list: &[&Match], who: &AccountId, w: u64) -> [Quest; 3] {
    let (mut played, mut wins, mut pair, mut solo, mut points, mut big, mut umpire) = (0, 0, 0, 0, 0, 0, 0);
    let mut foes = BTreeSet::new();
    for m in list.iter().filter(|m| week(m.created_ms) == w && matches!(m.phase, Phase::Settled | Phase::Confirmed)) {
        umpire += u32::from(m.owner == *who && !m.owner_plays);
        let (Some(win), Some(t), Some(r)) = (won(m, who), &m.teams, &m.result) else { continue };
        let a = t.team_of(who) == Some(Team::A);
        played += 1;
        wins += u32::from(win);
        pair += u32::from(m.kind == Kind::Doubles);
        solo += u32::from(win && m.kind == Kind::Singles);
        foes.extend(if a { &t.b } else { &t.a }.iter().copied());
        for (x, y) in &r.games {
            let (mine, theirs) = if a { (*x, *y) } else { (*y, *x) };
            points += mine as u32;
            big += u32::from(mine >= theirs + 8);
        }
    }
    let q = |name, have: u32, need| Quest { name, have: have.min(need), need };
    [
        q("Đánh 3 trận", played, 3),
        match w % 3 {
            0 => q("Thắng 2 trận", wins, 2),
            1 => q("Đánh 2 trận đôi", pair, 2),
            _ => q("Thắng 1 trận đơn", solo, 1),
        },
        match w % 4 {
            0 => q("Gặp 3 đối thủ khác nhau", foes.len() as u32, 3),
            1 => q("Ghi 100 điểm", points, 100),
            2 => q("Thắng một ván cách 8 điểm", big, 1),
            _ => q("Làm trọng tài 1 trận", umpire, 1),
        },
    ]
}

/// Số tuần đã hoàn thành đủ ba nhiệm vụ.
pub fn full_weeks(list: &[&Match], who: &AccountId) -> usize {
    let weeks: BTreeSet<u64> = list.iter().map(|m| week(m.created_ms)).collect();
    weeks.into_iter().filter(|w| quests(list, who, *w).iter().all(Quest::done)).count()
}

/// Lớp khung thẻ mở theo số tuần hoàn thành.
pub fn frame(weeks: usize) -> &'static str {
    match weeks {
        0 => "",
        1..=3 => "fr-gold",
        _ => "fr-royal",
    }
}

#[component]
pub fn QuestCard() -> Element {
    let st = (ctx().st)();
    let Some(me) = backend::identity().map(|i| i.account()) else { return rsx! {} };
    let now = backend::now_ms();
    let list = st.feed(&me);
    let qs = quests(&list, &me, week(now));
    let left = 7 - (day(now) + 3) % 7;
    let weeks = full_weeks(&list, &me);
    let next = match weeks {
        0 => "Xong cả ba để mở khung thẻ vàng.".to_string(),
        1..=3 => format!("Đã xong {weeks} tuần. Còn {} tuần nữa để mở khung hoàng gia.", 4 - weeks),
        _ => format!("Đã xong {weeks} tuần. Bạn có khung hoàng gia."),
    };
    rsx! {
        div { class: "card quests",
            div { class: "row spread", h3 { "Nhiệm vụ tuần" } span { class: "muted small", if left == 1 { "Hết hôm nay" } else { "Còn {left} ngày" } } }
            for q in qs {
                div { key: "{q.name}", class: if q.done() { "quest done" } else { "quest" },
                    span { class: "tickbox", if q.done() { Ic { n: "check" } } }
                    div { class: "grow", b { "{q.name}" } div { class: "bar", div { style: "width:{q.have * 100 / q.need}%" } } }
                    span { class: "num", "{q.have}/{q.need}" }
                }
            }
            p { class: "muted small", "{next}" }
        }
    }
}

// ───────────────────────── Mùa tháng ─────────────────────────

/// ELO tăng giảm trong tháng `(năm, tháng)` của từng người, cao trước. ELO chính không đặt lại.
pub fn season(st: &State, viewer: &AccountId, kind: Kind, when: (u64, u64)) -> Vec<(AccountId, i32, u32)> {
    let mut v: Vec<(AccountId, i32, u32)> = Vec::new();
    for m in st.feed(viewer).into_iter().filter(|m| m.kind == kind && month(m.created_ms) == when) {
        for (p, l) in &m.elo {
            match v.iter_mut().find(|x| x.0 == *p) {
                Some(x) => { x.1 += l.delta; x.2 += 1 }
                None => v.push((*p, l.delta, 1)),
            }
        }
    }
    v.retain(|x| x.0 == *viewer || st.are_friends(viewer, &x.0));
    v.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.cmp(&a.2)).then(a.0.cmp(&b.0)));
    v
}

#[component]
pub fn SeasonBoard(kind: Kind) -> Element {
    let c = ctx();
    let st = (c.st)();
    let Some(me) = backend::identity().map(|i| i.account()) else { return rsx! {} };
    let (y, m) = month(backend::now_ms());
    let now = season(&st, &me, kind, (y, m));
    let most = now.iter().map(|x| x.1.abs()).max().unwrap_or(0).max(1);
    let last = season(&st, &me, kind, if m == 1 { (y - 1, 12) } else { (y, m - 1) });
    let champ = last.first().filter(|x| x.1 > 0).map(|x| x.0);
    rsx! {
        h2 { "Mùa tháng {m}" }
        div { class: "card seasons",
            if now.is_empty() { p { class: "muted small", "Chưa có trận xếp hạng nào trong tháng này. Ai mở màn trước?" } }
            for (i, (p, d, n)) in now.into_iter().take(5).enumerate() {
                button { key: "{p}", class: "season", onclick: move |_| c.go(Screen::Player(p)),
                    span { class: "rank", "{i + 1}" }
                    span { class: "grow", span { class: "nm", "{st.name(&p)}" small { "{n} trận" } }
                        span { class: "swing", i { class: if d >= 0 { "up" } else { "down" }, style: "width:{d.abs() * 50 / most}%" } }
                    }
                    span { class: if d >= 0 { "elo-up" } else { "elo-down" }, {signed(d)} }
                }
            }
            if let Some(p) = champ { p { class: "small champ", Ic { n: "crown" } "Vô địch tháng trước: " b { "{st.name(&p)}" } } }
            p { class: "muted small", "Xếp theo điểm ELO kiếm được trong tháng. ELO chính không bị đặt lại." }
        }
    }
}

fn signed(d: i32) -> String {
    if d >= 0 { format!("+{d}") } else { format!("−{}", -d) }
}

// ───────────────────────── Âm thanh ─────────────────────────

pub fn sound_on() -> bool {
    backend::store().kv_get("fx_sound").ok().flatten().as_deref() != Some("0")
}
pub fn voice_on() -> bool {
    backend::store().kv_get("fx_voice").ok().flatten().as_deref() == Some("1")
}

pub fn play(name: &str) {
    if sound_on() {
        document::eval(&format!("window.fx?.play('{name}')"));
    }
}

/// Lời đọc sau một điểm, theo kiểu trọng tài: điểm bên giao cầu đọc trước.
pub fn call(before: &scoring::State, s: &scoring::State, winner: &str) -> String {
    if s.winner.is_some() {
        return format!("Kết thúc. {winner} thắng.");
    }
    if s.finished_games.len() > before.finished_games.len() {
        let (a, b) = *s.finished_games.last().unwrap_or(&(0, 0));
        return format!("Hết ván. {}, {}. Đổi sân.", a.max(b), a.min(b));
    }
    let (a, b) = if s.server == Team::A { s.score } else { (s.score.1, s.score.0) };
    let mut t = if a == b { format!("{a} đều") } else { format!("{a}, {b}") };
    if a != b && s.server != before.server {
        t = format!("Đổi giao cầu. {t}");
    }
    if s.change_ends {
        t += ". Đổi sân";
    }
    t
}

pub fn say(text: &str) {
    if voice_on() {
        document::eval(&format!("window.fx?.say({})", serde_json::json!(text)));
    }
}

/// Nút bật tắt âm thanh, đọc điểm (và chuyển động, ở Hồ sơ).
#[component]
pub fn SoundToggles(#[props(default)] motion: bool) -> Element {
    let c = ctx();
    let mut snd = use_signal(sound_on);
    let mut voc = use_signal(voice_on);
    let set = |k: &str, v: bool| {
        let _ = backend::store().kv_set(k, if v { "1" } else { "0" });
    };
    rsx! {
        div { class: "row toggles",
            button { class: if snd() { "picked" }, "aria-pressed": snd(), onclick: move |_| { snd.toggle(); set("fx_sound", snd()); play("hit") }, Ic { n: "sound" } "Âm thanh" }
            button { class: if voc() { "picked" }, "aria-pressed": voc(), onclick: move |_| async move {
                if voc() {
                    voc.set(false);
                    set("fx_voice", false);
                } else if document::eval("return await window.fx.hasVoice()").await.is_ok_and(|v| v.as_bool() == Some(true)) {
                    voc.set(true);
                    set("fx_voice", true);
                    say("Bật đọc điểm");
                } else {
                    c.say("Máy này chưa có giọng đọc tiếng Việt");
                }
            }, Ic { n: "voice" } "Đọc điểm" }
            if motion {
                button { class: if !crate::STILL() { "picked" }, "aria-pressed": !crate::STILL(), onclick: move |_| {
                    let still = !crate::STILL();
                    *crate::STILL.write() = still;
                    set("fx_motion", !still);
                }, Ic { n: "motion" } "Chuyển động" }
            }
        }
    }
}

// ───────────────────────── Thẻ khoe ─────────────────────────

/// Giấy phép CC yêu cầu ghi tác giả trên bản chia sẻ.
fn credit(keys: impl IntoIterator<Item = String>) -> String {
    let set: BTreeSet<String> = keys
        .into_iter()
        .chain(["arena".to_string()])
        .map(|k| { let p = photo(&k); format!("{}: {} ({})", p.name, p.credit.0, p.credit.1) })
        .collect();
    format!("Ảnh: {} · Wikimedia Commons", set.into_iter().collect::<Vec<_>>().join(", "))
}

fn draw(mut c: Ctx, what: &'static str, data: serde_json::Value) {
    spawn(async move {
        match document::eval(&format!("return await window.fx.{what}({data})")).await {
            Ok(serde_json::Value::String(url)) => c.share.set(Some(url)),
            _ => c.say("Máy này không vẽ được ảnh"),
        }
    });
}

pub fn share_match(c: Ctx, m: &Match) {
    let st = (c.st)();
    let (Some(t), Some(r)) = (&m.teams, &m.result) else { return };
    let team = |ids: &[AccountId], x: Team| {
        let p: Vec<_> = ids
            .iter()
            .map(|p| serde_json::json!({ "n": st.name(p), "ph": photo(&backend::banner(&st, p)).key, "d": m.elo.get(p).map(|l| format!("{} ELO", signed(l.delta))) }))
            .collect();
        serde_json::json!({ "p": p, "win": r.winner == x })
    };
    let sets = (r.games.iter().filter(|g| g.0 > g.1).count(), r.games.iter().filter(|g| g.1 > g.0).count());
    let data = serde_json::json!({
        "label": format!("Đánh {} · {}", fmt::kind(m.kind).to_lowercase(), if m.ranked { "Xếp hạng" } else { "Giao hữu" }),
        "teams": [team(&t.a, Team::A), team(&t.b, Team::B)],
        "sets": format!("{}:{}", sets.0, sets.1),
        "title": format!("{} chiến thắng", fmt::names(&st, if r.winner == Team::A { &t.a } else { &t.b })),
        "games": r.games.iter().map(|(a, b)| format!("{a}-{b}")).collect::<Vec<_>>(),
        "credit": credit(t.a.iter().chain(&t.b).map(|p| photo(&backend::banner(&st, p)).key.to_string())),
    });
    draw(c, "match", data);
}

pub fn share_player(c: Ctx, p: AccountId) {
    let st = (c.st)();
    let rules = rating::Ruleset::v1();
    let (s, d) = (st.head(&p, Kind::Singles, &rules), st.head(&p, Kind::Doubles, &rules));
    let (h, kind) = if d.rating > s.rating { (d, Kind::Doubles) } else { (s, Kind::Singles) };
    let all = stats(&st, &p, &p, None);
    let card = st.accounts.get(&p).map(|a| a.card.clone()).unwrap_or_default();
    let real = tally(&st, &p, &p).axes();
    let own = card.skills.filter(|_| overall(&real).is_none());
    let (labels, axes, note) = match own {
        Some(v) => (SELF_AXES, v.map(Some), "Tự chấm"),
        None => (REAL_AXES, real, "Tính từ trận đã đánh"),
    };
    let ph = photo(&backend::banner(&st, &p));
    let data = serde_json::json!({
        "name": st.name(&p), "ph": ph.key, "accent": ph.accent,
        "motto": if card.motto.is_empty() { String::new() } else { format!("“{}”", card.motto) },
        "tier": fmt::tier(h.rating, h.games), "elo": h.rating.to_string(), "kind": format!("ELO đánh {}", fmt::kind(kind).to_lowercase()),
        "stats": [(all.total().to_string(), "Trận"), (all.rate(), "Tỉ lệ thắng"), (all.best.to_string(), "Chuỗi thắng")],
        "labels": labels, "axes": axes, "note": note, "credit": credit([ph.key.to_string()]),
    });
    draw(c, "player", data);
}

/// Xem trước rồi mới gửi. Nằm ở gốc app nên phủ cả màn hình.
#[component]
pub fn ShareSheet() -> Element {
    let mut c = ctx();
    let Some(url) = (c.share)() else { return rsx! {} };
    rsx! {
        div { class: "modal-bg share", onclick: move |_| c.share.set(None),
            div { class: "modal", onclick: move |e| e.stop_propagation(),
                img { src: "{url}", alt: "Thẻ khoe" }
                button { class: "primary cta", onclick: move |_| async move {
                    if document::eval("return await window.fx.send()").await.is_ok_and(|v| v.as_bool() == Some(false)) {
                        c.say("Đã lưu ảnh vào máy. Nếu không thấy, nhấn giữ ảnh để lưu.");
                    }
                }, Ic { n: "share" } "Gửi ảnh" }
                div { class: "row",
                    button { class: "grow", onclick: move |_| { document::eval("window.fx.save()"); }, "Lưu ảnh" }
                    button { class: "grow", onclick: move |_| c.share.set(None), "Đóng" }
                }
            }
        }
    }
}

// ───────────────────────── Lên hạng ─────────────────────────

/// So hạng hiện tại với hạng đã thấy lần trước; tăng thì ăn mừng.
/// Lần đầu có tính năng này thì chỉ ghi nhớ, không báo hạng cũ.
fn climbed(seen: Option<i32>, now: i32) -> bool {
    seen.is_some_and(|s| now > s)
}

#[component]
pub fn LevelUp() -> Element {
    let c = ctx();
    // (đơn/đôi, hạng, lần đầu có hạng)
    let mut up = use_signal(|| None::<(Kind, usize, bool)>);
    use_effect(move || {
        let st = (c.st)();
        let Some(me) = backend::identity().map(|i| i.account()) else { return };
        for k in [Kind::Singles, Kind::Doubles] {
            let h = st.head(&me, k, &rating::Ruleset::v1());
            let now = tier_ix(h.rating, h.games).map_or(-1, |i| i as i32);
            let key = format!("tier_seen:{}:{k:?}", me.to_hex());
            let seen = backend::store().kv_get(&key).ok().flatten().and_then(|v| v.parse().ok());
            if seen != Some(now) {
                let _ = backend::store().kv_set(&key, &now.to_string());
            }
            if climbed(seen, now) {
                up.set(Some((k, now as usize, seen == Some(-1))));
                play("tier");
            }
        }
    });
    let Some((k, ix, first)) = up() else { return rsx! {} };
    // Đang cầm bảng điểm thì để dành, xong trận mới hiện.
    let st = (c.st)();
    if let Screen::Match(id) = (c.screen)()
        && st.matches.get(&id).is_some_and(|m| m.phase == Phase::Playing)
    {
        return rsx! {};
    }
    rsx! {
        div { class: "levelup", role: "dialog", "aria-label": "Lên hạng {TIERS[ix].name}",
            div { class: "rays", "aria-hidden": "true" }
            div { class: "feathers", "aria-hidden": "true",
                for i in 0..18 { i { key: "{i}", style: "left:{(i * 37 + 5) % 98}%;animation-delay:{(i * 53 % 17) as f32 / 10.0}s;--dx:{(i * 29 % 90) - 45}px;--r:{(i * 97 % 700) - 350}deg" } }
            }
            span { class: "lv-kind", "Đánh {fmt::kind(k).to_lowercase()}" }
            TierBadge { ix: Some(ix), size: 230 }
            span { class: "lv-word", if first { "Nhận hạng" } else { "Lên hạng" } }
            b { class: "lv-name", "{TIERS[ix].name}" }
            button { class: "primary cta", onclick: move |_| {
                up.set(None);
                if let Some(me) = backend::identity().map(|i| i.account()) { share_player(c, me) }
            }, Ic { n: "share" } "Khoe thẻ" }
            button { class: "ghost", onclick: move |_| up.set(None), "Tiếp tục" }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use badminton_core::event::{MatchResult, Mode};
    use badminton_core::state::Teams;
    use scoring::{Format, Scoreboard, Setup};

    fn id(n: u8) -> AccountId {
        serde_json::from_value(serde_json::json!(format!("{n:02x}").repeat(32))).unwrap()
    }

    fn game(ms: u64, a: &[u8], b: &[u8], games: &[(u8, u8)]) -> Match {
        let v = |x: &[u8]| x.iter().map(|n| id(*n)).collect::<Vec<_>>();
        let kind = if a.len() > 1 { Kind::Doubles } else { Kind::Singles };
        let wins = games.iter().filter(|g| g.0 > g.1).count() * 2 > games.len();
        Match {
            id: format!("{ms}{a:?}{b:?}"), owner: id(a[0]), created_ms: ms, kind, ranked: true, mode: Mode::Referee, format: Format::bwf(kind),
            invited: vec![], owner_plays: true,
            teams: Some(Teams { a: v(a), b: v(b), first_server: Team::A, server_player: 0, receiver_player: 0 }),
            started: true, cancelled: false,
            result: Some(MatchResult { games: games.to_vec(), winner: if wins { Team::A } else { Team::B }, rallies: None }),
            result_rev: 1, finished_ms: 0, disputes: Default::default(), video: None, analysis: None, photos: vec![],
            note: String::new(), reactions: Default::default(), comments: vec![], elo: Default::default(), phase: Phase::Settled,
        }
    }

    /// Bảng LED chỉ chạy tin có thật: chưa có trận thì chỉ có lời chào, không bịa kết quả hay người dẫn đầu.
    #[test]
    fn headlines_never_invent_results() {
        let v = headlines(&State::default(), &id(1));
        assert!(!v.is_empty());
        assert!(v.iter().all(|s| !s.contains("thắng") && !s.contains("ELO") && !s.contains("dẫn đầu")));
    }

    #[test]
    fn calendar_uses_vietnam_time() {
        let sun = 1_798_390_799_000; // CN 27/12/2026 23:59:59 giờ VN
        assert_eq!(week(sun) + 1, week(sun + 1000), "thứ Hai sang tuần mới");
        assert_eq!(week(sun + 1000), week(sun + 1000 + 6 * 86_400_000));
        assert_eq!(month(sun), (2026, 12));
        assert_eq!(month(sun + 5 * 86_400_000), (2027, 1));
        assert_eq!(month(1_709_200_000_000), (2024, 2)); // 29/2/2024
    }

    #[test]
    fn duel_counts_both_sides() {
        let ms = [game(3, &[1], &[2], &[(21, 9), (21, 9)]), game(2, &[2], &[1], &[(21, 9), (21, 9)]), game(1, &[1, 2], &[3, 4], &[(21, 9), (21, 9)])];
        let list: Vec<&Match> = ms.iter().collect();
        let d = duel(&list, &id(1), &id(2));
        assert_eq!((d.against.clone(), d.together.clone()), (vec![true, false], vec![true]));
        assert_eq!(duel(&list, &id(2), &id(1)).score(), (1, 1));
        assert_eq!(duel(&list, &id(1), &id(9)), Duel::default());
        let mut open = game(4, &[1], &[2], &[(21, 9), (21, 9)]);
        open.phase = Phase::Playing;
        assert!(duel(&[&open], &id(1), &id(2)).against.is_empty(), "chưa có kết quả thì chưa tính");
    }

    #[test]
    fn pairs_need_two_games_and_rank_by_rate() {
        let win = [(21, 9), (21, 9)];
        let ms = [
            game(1, &[1, 2], &[3, 4], &win), game(2, &[2, 1], &[3, 4], &win), game(3, &[3, 4], &[1, 2], &win),
            game(4, &[1, 3], &[2, 4], &win), game(5, &[5, 6], &[1, 2], &win), game(6, &[5, 6], &[1, 2], &win), game(7, &[1], &[2], &win),
        ];
        let list: Vec<&Match> = ms.iter().collect();
        let v = pairs(&list, &[id(1), id(2), id(3), id(4)]);
        // 1&2 đánh 5 trận thắng 2; 3&4 đánh 3 thắng 1; 1&3 mới một trận; 5&6 không trong nhóm.
        assert_eq!(v.iter().map(|p| (p.who, p.wins, p.total)).collect::<Vec<_>>(), vec![([id(1), id(2)], 2, 5), ([id(3), id(4)], 1, 3)]);
        assert!(pairs(&[], &[id(1)]).is_empty());
    }

    #[test]
    fn chase_points_at_the_next_rung() {
        let b = [(id(1), 1260, 12), (id(2), 1250, 12), (id(3), 1100, 12)];
        assert_eq!(chase(&b, &id(9)), None);
        assert_eq!(chase(&b[..1], &id(1)), None, "một mình trên bảng thì chưa có ai để đuổi");
        let top = chase(&b, &id(1)).unwrap();
        assert_eq!((top.place, top.other, top.gap), (1, id(2), 10));
        let two = chase(&b, &id(2)).unwrap();
        assert!(two.place == 2 && two.other == id(1) && two.gap == 10 && two.enough());
        let far = chase(&b, &id(3)).unwrap();
        assert!(far.gap == 150 && !far.enough() && far.win.0 > 0 && far.win.1 < 0);
    }

    /// Sổ ELO giả: người `n` có điểm `r` sau `g` trận.
    fn rated(v: &[(u8, i32, u32)]) -> State {
        let mut st = State::default();
        for (n, r, g) in v {
            let l = badminton_core::state::Link { match_id: "x".into(), before: *r, after: *r, delta: 0, games_after: *g };
            for k in [Kind::Singles, Kind::Doubles] { st.ledgers.insert((id(*n), k.into()), vec![l.clone()]); }
        }
        st
    }

    #[test]
    fn suggestions_are_the_most_even() {
        let st = rated(&[(1, 1500, 20), (2, 1300, 20), (3, 1480, 20), (4, 1310, 20), (5, 1000, 20)]);
        let four = [id(1), id(2), id(3), id(4)];
        // 1500+1300 gặp 1480+1310 là cân nhất.
        let k = fairest(&st, Kind::Doubles, &four);
        let all = splits(&four);
        assert_eq!(all[k], (vec![id(1), id(2)], vec![id(3), id(4)]));
        // Cùng con số với màn đối đầu.
        let mut m = game(1, &[1, 3], &[2, 4], &[]);
        m.kind = Kind::Doubles;
        assert_eq!(crate::game::odds(&st, &m), Some(chance(&st, Kind::Doubles, &[id(1), id(3)], &[id(2), id(4)]).0));
        let pool = [id(2), id(3), id(4), id(5)];
        assert_eq!(suggest(&st, Kind::Singles, &[id(1)], &pool, 1), Some(vec![id(3)]));
        let mut s = suggest(&st, Kind::Doubles, &[id(1)], &pool, 3).unwrap();
        s.sort();
        assert_eq!(s, vec![id(2), id(3), id(4)]);
        assert_eq!(suggest(&st, Kind::Doubles, &[id(1)], &pool[..2], 3), None);
        assert_eq!(suggest(&st, Kind::Singles, &[id(1), id(2)], &pool, 0), None);
        let (_, (up, down)) = chance(&st, Kind::Singles, &[id(1)], &[id(3)]);
        assert!(up > 0 && down < 0);
    }

    #[test]
    fn gained_only_counts_after_the_mark() {
        let mut a = game(100, &[1], &[2], &[(21, 9), (21, 9)]);
        a.elo.insert(id(1), badminton_core::state::Link { match_id: a.id.clone(), before: 1200, after: 1220, delta: 20, games_after: 1 });
        assert_eq!((gained(&[&a], &id(1), 50), gained(&[&a], &id(1), 101), gained(&[&a], &id(2), 0)), (20, 0, 0));
    }

    #[test]
    fn quests_count_only_this_week() {
        let w = 604_800_000u64;
        // Đủ mọi loại nhiệm vụ trong một tuần: 2 đôi + 2 đơn thắng, 4 đối thủ, >100 điểm; và một trận trọng tài.
        let mk = |t: u64| {
            let mut u = game(t + 5, &[2], &[3], &[(21, 5), (21, 5)]);
            u.owner = id(1);
            u.owner_plays = false;
            vec![game(t + 1, &[1, 2], &[3, 4], &[(21, 5), (21, 5)]), game(t + 2, &[1, 2], &[5, 6], &[(21, 5), (21, 5)]), game(t + 3, &[1], &[3], &[(21, 5), (21, 5)]), u]
        };
        for k in 0..12 {
            let t = (2900 + k) * w;
            let ms = mk(t);
            let list: Vec<&Match> = ms.iter().collect();
            assert!(quests(&list, &id(1), week(t)).iter().all(Quest::done), "{:?}", quests(&list, &id(1), week(t)));
            assert_eq!(quests(&list, &id(1), week(t) + 1).iter().map(|q| q.have).sum::<u32>(), 0);
            assert_eq!((full_weeks(&list, &id(1)), full_weeks(&list, &id(6))), (1, 0));
        }
    }

    #[test]
    fn tier_party_only_when_climbing() {
        assert!(!climbed(None, 3) && !climbed(Some(3), 3) && !climbed(Some(3), 2));
        assert!(climbed(Some(-1), 1) && climbed(Some(2), 3));
    }

    #[test]
    fn umpire_calls() {
        let mut b = Scoreboard::new(Setup::singles(Team::A)).unwrap();
        let mut hit = |t: Team| { let old = b.state(); let s = b.point(t).unwrap(); call(&old, &s, "X") };
        assert_eq!(hit(Team::A), "1, 0");
        assert_eq!(hit(Team::B), "1 đều");
        assert_eq!(hit(Team::B), "2, 1");
        assert_eq!(hit(Team::A), "2 đều");
        assert_eq!(hit(Team::B), "Đổi giao cầu. 3, 2");
        for _ in 0..17 { hit(Team::B); }
        assert_eq!(hit(Team::B), "Hết ván. 21, 2. Đổi sân.");
        for _ in 0..20 { hit(Team::B); }
        assert_eq!(hit(Team::B), "Kết thúc. X thắng.");
    }
}
