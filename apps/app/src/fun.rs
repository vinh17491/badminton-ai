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

/// Ô kình địch ở sảnh.
#[component]
pub fn RivalTile() -> Element {
    let c = ctx();
    let st = (c.st)();
    let Some(me) = backend::identity().map(|i| i.account()) else { return rsx! {} };
    let Some((p, d)) = rival(&st, &me) else { return rsx! {} };
    let (w, l) = d.score();
    let word = match w.cmp(&l) {
        std::cmp::Ordering::Greater => "Bạn đang dẫn",
        std::cmp::Ordering::Less => "Đang chờ bạn gỡ",
        std::cmp::Ordering::Equal => "Bất phân thắng bại",
    };
    rsx! {
        button { class: "rival", onclick: move |_| c.go(Screen::Player(p)),
            span { class: "half", Bg { k: backend::banner(&st, &me) } }
            span { class: "half", Bg { k: backend::banner(&st, &p) } }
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
    let last = season(&st, &me, kind, if m == 1 { (y - 1, 12) } else { (y, m - 1) });
    let champ = last.first().filter(|x| x.1 > 0).map(|x| x.0);
    rsx! {
        h2 { "Mùa tháng {m}" }
        div { class: "card",
            if now.is_empty() { p { class: "muted small", "Chưa có trận xếp hạng nào trong tháng này. Ai mở màn trước?" } }
            for (i, (p, d, n)) in now.into_iter().take(5).enumerate() {
                div { key: "{p}", class: "elorow click", onclick: move |_| c.go(Screen::Player(p)),
                    span { class: "rank", "{i + 1}" }
                    crate::game::Who { p, size: 38 }
                    div { class: "grow", div { class: "nm", "{st.name(&p)}" } div { class: "muted small", "{n} trận" } }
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
