//! Bảng tin trận đấu (kiểu mạng xã hội) — LOCAL_FIRST mục 6.

use crate::card::{self, Art, Bg, MiniCard, PlayerHero, Radar};
use badminton_core::AccountId;
use crate::fun::{QuestCard, RivalTile};
use crate::game::{self, Ic};
use crate::{Screen, backend, ctx, fmt};
use badminton_core::Body;
use badminton_core::state::{Match, Phase};
use dioxus::prelude::*;
use scoring::Kind;
use std::time::Duration;

pub const REACTIONS: [&str; 6] = ["👍", "❤️", "🔥", "👏", "😮", "😂"];

#[component]
pub fn Feed() -> Element {
    let c = ctx();
    let st = (c.st)();
    let Some(me) = backend::identity().map(|i| i.account()) else { return rsx! {} };
    // Trận của mình còn dang dở lên trước, để bấm vào làm tiếp.
    let mine_open = |m: &Match| {
        (m.owner == me || m.players().contains(&me)) && !matches!(m.phase, Phase::Settled | Phase::Confirmed | Phase::Cancelled)
    };
    let feed = st.feed(&me);
    let open: Vec<String> = feed.iter().filter(|m| mine_open(m)).map(|m| m.id.clone()).collect();
    let rest: Vec<String> = feed.iter().filter(|m| !mine_open(m)).map(|m| m.id.clone()).collect();
    let rules = rating::Ruleset::v1();
    let (board, _) = crate::fun::ladder(&st, &me, Kind::Singles);
    let place = board.iter().position(|b| b.0 == me).map(|i| i + 1);
    let mut friends = st.friends_of(&me);
    friends.sort_by_key(|p| std::cmp::Reverse(st.head(p, Kind::Singles, &rules).rating.max(st.head(p, Kind::Doubles, &rules).rating)));
    let skill = card::tally(&st, &me, &me).axes();
    let own = st.accounts.get(&me).and_then(|a| a.card.skills).map(|s| s.map(Some));
    let played = feed.iter().filter(|m| game::won(m, &me).is_some()).count();
    let fresh = played == 0 && open.is_empty();
    let alone = friends.is_empty();
    let mut more = use_signal(|| 0usize);
    let hidden = rest.len().saturating_sub(FULL + (more() + 1) * SLIM);
    let accent = card::photo(&backend::banner(&st, &me)).accent;
    rsx! {
        div { class: "l-hero", PlayerHero { p: me, stage: true,
            div { class: "st-go",
                button { class: "primary cta", onclick: move |_| c.go(if alone { Screen::Friends } else { Screen::NewMatch }),
                    if alone { Ic { n: "friends" } "Thêm bạn bè" } else { Ic { n: "play" } "Vào trận" }
                }
                button { class: "st-more", onclick: move |_| c.go(Screen::Profile), "Hồ sơ" }
            }
        } }
        Led {}
        if !open.is_empty() {
            div { class: "opens", for mid in open { OpenRow { key: "open{mid}", mid: mid.clone() } } }
        }
        if fresh { FirstMatch { friends: friends.clone() } }
        if !alone { Arenas {} }
        div { class: "lobby",
            div { class: "tiles", style: "--me:{accent}",
                button { class: "tile standing", onclick: move |_| c.go(Screen::Ranking),
                    Art { k: "trophy" }
                    if let Some(n) = place { span { class: "place", small { "#" } "{n}" } }
                    b { "Xếp hạng" }
                    span { if place.is_some() { "trong {board.len()} người đánh đơn" } else { "Đánh 1 trận đơn để có tên" } }
                }
                button { class: "tile", onclick: move |_| c.go(Screen::Profile),
                    if let (Some(v), true) = (own, played < 2) { Radar { labels: card::SELF_AXES, v, mini: true } }
                    else { Radar { labels: card::REAL_AXES, v: skill, mini: true } }
                    b { "Chỉ số" }
                    span { if let Some(o) = card::overall(&skill) { "Tổng {o}" } else if played >= 2 { "Chưa đủ để tính tổng" } else if own.is_some() { "Bạn tự chấm" } else { "Mở sau {2 - played} trận nữa" } }
                }
            }
            div { class: "low", QuestCard {} RivalTile {} }
            if !friends.is_empty() {
                section { class: "rail",
                    h2 { "Đối thủ và đồng đội" }
                    div { class: "roster", for p in friends { MiniCard { key: "{p}", p } } }
                }
            }
        }
        if !rest.is_empty() {
            h2 { "Lịch sử đấu" }
            div { class: "history", for mid in rest.iter().take(FULL) { MatchCard { key: "{mid}", mid: mid.clone() } } }
            if rest.len() > FULL {
                div { class: "log", for mid in rest.iter().skip(FULL).take((more() + 1) * SLIM) { MatchLine { key: "{mid}", mid: mid.clone() } } }
            }
            if hidden > 0 { button { class: "ghost big", onclick: move |_| more += 1, "Xem thêm {hidden.min(SLIM)} trận cũ hơn" } }
        }
    }
}

/// Lịch sử: vài trận mới nhất hiện thẻ có ảnh, trận cũ hơn một dòng không ảnh cho nhẹ máy và dễ dò.
const FULL: usize = 3;
const SLIM: usize = 12;

/// Ba lối vào sân, mỗi lối một clip: chọn là màn Lập trận mở sẵn đúng kiểu đó.
#[component]
fn Arenas() -> Element {
    let c = ctx();
    let ways = [
        ("smash", "Đánh đơn", "Một đấu một, ELO riêng", (Kind::Singles, true)),
        ("shida", "Đánh đôi", "App tự chia đội cân nhất", (Kind::Doubles, true)),
        ("arena", "Làm trọng tài", "Bấm điểm cho người khác", (Kind::Singles, false)),
    ];
    rsx! {
        section { class: "arenas",
            for (k, t, sub, way) in ways {
                button { key: "{t}", class: "lane", onclick: move |_| crate::ui_social::enter(c, way),
                    Bg { k, clip: true }
                    b { "{t}" }
                    span { "{sub}" }
                    i { class: "go", Ic { n: "play" } }
                }
            }
        }
    }
}

/// Lời mở màn cho người chưa đánh trận nào: đúng một việc nên làm trước.
#[component]
fn FirstMatch(friends: Vec<AccountId>) -> Element {
    let alone = friends.is_empty();
    let steps = [
        ("friends", if alone { "Kết bạn" } else { "Chọn đối thủ" }, if alone { "Trận đấu chỉ chọn được người trong danh sách bạn bè.".to_string() } else { format!("Nhóm có {} người đang chờ.", friends.len()) }),
        ("whistle", "Bấm điểm", "Một máy bấm cho cả hai bên, app lo luật.".to_string()),
        ("trophy", "Nhận ELO", "Lưu kết quả là tính ngay, 10 trận thì có hạng.".to_string()),
    ];
    rsx! {
        section { class: "first",
            div { class: "first-t",
                h2 { "Trận đầu tiên của bạn" }
            }
            ol { for (i, (icon, t, sub)) in steps.into_iter().enumerate() {
                li { key: "{i}", class: if i == 0 { "now" }, span { class: "first-i", Ic { n: icon } } div { b { "{t}" } span { "{sub}" } } }
            } }
        }
    }
}

/// Một trận cũ trên một dòng.
#[component]
fn MatchLine(mid: String) -> Element {
    let c = ctx();
    let st = (c.st)();
    let Some(m) = st.matches.get(&mid) else { return rsx! {} };
    let me = backend::identity().map(|i| i.account());
    let mine = me.and_then(|me| game::won(m, &me));
    let delta = me.and_then(|me| m.elo.get(&me)).map(|l| l.delta);
    let (a, b) = match &m.teams {
        Some(t) => (fmt::names(&st, &t.a), fmt::names(&st, &t.b)),
        None => (fmt::names(&st, &m.players()), String::new()),
    };
    let won = m.result.as_ref().map(|r| r.winner);
    let (cls, word) = match mine {
        Some(true) => ("win", "Thắng"),
        Some(false) => ("loss", "Bại"),
        None if won.is_none() => ("", fmt::phase(m).0),
        None => ("", "Bạn bè"),
    };
    let when = fmt::ago(m.created_ms);
    rsx! {
        article { class: "match slim {cls}",
            button { class: "click", onclick: move |_| c.go(Screen::Match(mid.clone())),
                span { class: "sl-r", "{word}" }
                span { class: "sl-who",
                    span { class: if won == Some(scoring::Team::B) { "lose" }, "{a}" }
                    if !b.is_empty() { i { "gặp" } span { class: if won == Some(scoring::Team::A) { "lose" }, "{b}" } }
                }
                span { class: "sl-s", "{fmt::score(m)}" }
                span { class: "sl-m", "{fmt::kind(m.kind)} · {when}" }
                if let Some(d) = delta { span { class: if d >= 0 { "elo-up" } else { "elo-down" }, if d >= 0 { "+{d}" } else { "−{-d}" } } } else { span {} }
            }
        }
    }
}

/// Bảng LED quanh sân: tin thật của nhóm chạy ngang.
#[component]
pub fn Led() -> Element {
    let st = (ctx().st)();
    let Some(me) = backend::identity().map(|i| i.account()) else { return rsx! {} };
    let news = crate::fun::headlines(&st, &me);
    let len: usize = news.iter().map(|n| n.chars().count() + 8).sum();
    // Ít tin thì lặp cho đủ một vòng rộng hơn màn hình lớn.
    let rep = (260 / len.max(1) + 1).min(8);
    let secs = len * rep / 7;
    rsx! {
        div { class: "ledboard", role: "marquee", "aria-label": news.join(". "),
            div { class: "ledrun", style: "animation-duration:{secs}s", "aria-hidden": "true",
                for k in 0..rep * 2 { for (i, n) in news.iter().enumerate() { span { key: "{k}-{i}", class: "led{(i + k * news.len()) % 4}", "{n}" } } }
            }
        }
    }
}

#[component]
fn OpenRow(mid: String) -> Element {
    let c = ctx();
    let st = (c.st)();
    let Some(m) = st.matches.get(&mid) else { return rsx! {} };
    let (label, cls) = fmt::phase(m);
    let who = match &m.teams {
        Some(t) => format!("{} vs {}", fmt::names(&st, &t.a), fmt::names(&st, &t.b)),
        None => fmt::names(&st, &m.players()),
    };
    rsx! {
        button { class: "openrow {cls}", onclick: move |_| c.go(Screen::Match(mid.clone())),
            span { class: "grow",
                span { class: "phase", "{label}" }
                span { class: "nm", "{who}" }
                span { class: "muted small", "{fmt::kind(m.kind)} · {ranked(m)}" }
            }
            Ic { n: "next" }
        }
    }
}

pub fn ranked(m: &Match) -> &'static str {
    if m.ranked { "Xếp hạng" } else { "Giao hữu" }
}

#[component]
pub fn MatchCard(mid: String) -> Element {
    let c = ctx();
    let st = (c.st)();
    let Some(m) = st.matches.get(&mid) else { return rsx! {} };
    let me = backend::identity().map(|i| i.account());
    let (label, cls) = fmt::phase(m);
    let (ta, tb) = match &m.teams {
        Some(t) => (t.a.clone(), t.b.clone()),
        None => (m.players().into_iter().take(1).collect(), m.players().into_iter().skip(1).collect()),
    };
    let mine = me.and_then(|me| game::won(m, &me));
    let winner = m.result.as_ref().map(|r| r.winner);
    let games = m.result.as_ref().map(|r| r.games.clone()).unwrap_or_default();
    let sets = (games.iter().filter(|(a, b)| a > b).count(), games.iter().filter(|(a, b)| b > a).count());
    let photos = m.photos.len();
    let cover = m.photos.first().map(|p| p.hash.clone());
    let my_elo = me.and_then(|me| m.elo.get(&me)).map(|l| l.delta);
    let open = mid.clone();
    let when = fmt::ago(m.created_ms);
    let edge = match mine {
        Some(true) => "win",
        Some(false) => "loss",
        None => "",
    };
    let side = |ids: Vec<badminton_core::AccountId>, k: &'static str, lost: bool| {
        rsx! {
            div { class: "vside {k}", class: if lost { "lost" },
                for p in ids { div { key: "{p}", class: "vp", Bg { k: backend::banner(&st, &p) } b { "{st.name(&p)}" } } }
            }
        }
    };
    let duo = ta.len() > 1;
    rsx! {
        article { class: "match {edge}",
            div { class: "click", onclick: move |_| c.go(Screen::Match(open.clone())),
                div { class: if duo { "arena mini duo" } else { "arena mini" },
                    {side(ta, "a", winner == Some(scoring::Team::B))}
                    div { class: "vmid",
                        if games.is_empty() { span { class: "vsword", "VS" } }
                        else { div { class: "sets", "{sets.0}" i { ":" } "{sets.1}" } }
                    }
                    {side(tb, "b", winner == Some(scoring::Team::A))}
                }
                div { class: "mh",
                    match mine {
                        Some(true) => rsx! { span { class: "verdict", "Thắng" } },
                        Some(false) => rsx! { span { class: "verdict", "Bại" } },
                        None => rsx! { span { class: "pill {cls}", "{label}" } },
                    }
                    div { class: "games", for (i, (a, b)) in games.iter().enumerate() { span { key: "{i}", "{a}-{b}" } } }
                    if let Some(d) = my_elo {
                        span { class: if d >= 0 { "elo-up" } else { "elo-down" }, if d >= 0 { "+{d} ELO" } else { "−{-d} ELO" } }
                    }
                }
                p { class: "muted small mwhen", "{fmt::kind(m.kind)} · {ranked(m)} · {when}" }
                if let Some(h) = cover { Photo { hash: h, class: "cover" } }
                div { class: "badges",
                    if m.has_video() { span { class: "badge on", Ic { n: "camera" } "Có video" } }
                    if m.analyzed() { span { class: "badge on", Ic { n: "scan" } "Đã phân tích" } }
                    if photos > 0 { span { class: "badge on", Ic { n: "photo" } "{photos} ảnh" } }
                }
            }
            ReactionBar { mid: mid.clone() }
        }
    }
}

/// Hàng nút dưới mỗi trận: Cảm xúc (bấm = 👍, nhấn giữ 0.5 giây = chọn cảm xúc), Bình luận, Xem.
#[component]
pub fn ReactionBar(mid: String, #[props(default = true)] detail: bool) -> Element {
    let c = ctx();
    let st = (c.st)();
    let Some(m) = st.matches.get(&mid) else { return rsx! {} };
    let me = backend::identity().map(|i| i.account());
    let mine = me.and_then(|me| m.reactions.get(&me).cloned());
    let total = m.reactions.len();
    let summary: String = {
        let mut v: Vec<&String> = m.reactions.values().collect();
        v.sort();
        v.dedup();
        v.into_iter().take(3).cloned().collect()
    };
    let comments = m.comments.len();
    let mut picker = use_signal(|| false);
    let mut press = use_signal(|| 0u64);
    let mut long_fired = use_signal(|| false);
    let (m1, m2, m3) = (mid.clone(), mid.clone(), mid.clone());
    let mine2 = mine.clone();
    rsx! {
        div { class: "actions",
            button {
                class: if mine.is_some() { "mine" } else { "" },
                onpointerdown: move |_| {
                    let id = press() + 1;
                    press.set(id);
                    long_fired.set(false);
                    spawn(async move {
                        crate::sleep(Duration::from_millis(500)).await;
                        if press() == id {
                            long_fired.set(true);
                            picker.set(true);
                        }
                    });
                },
                onpointerup: move |_| {
                    press.set(press() + 1);
                    if !long_fired() {
                        // Bấm nhanh: bật/tắt 👍
                        let emoji = if mine2.is_some() { None } else { Some("👍".to_string()) };
                        c.act(Body::ReactionSet { match_id: m1.clone(), emoji });
                    }
                },
                onpointerleave: move |_| press.set(press() + 1),
                oncontextmenu: move |e| e.prevent_default(),
                if total == 0 { Ic { n: "fire" } "Cảm xúc" }
                else if let Some(e) = &mine { "{e} {total}" }
                else { "{summary} {total}" }
            }
            button { onclick: move |_| c.go(Screen::Match(m2.clone())), Ic { n: "chat" } "{comments}" }
            if detail { button { onclick: move |_| c.go(Screen::Match(m3.clone())), "Chi tiết" Ic { n: "next" } } }
        }
        if picker() {
            div { class: "picker",
                for e in REACTIONS {
                    button {
                        key: "{e}",
                        onclick: {
                            let mid = mid.clone();
                            move |_| {
                                c.act(Body::ReactionSet { match_id: mid.clone(), emoji: Some(e.to_string()) });
                                picker.set(false);
                            }
                        },
                        "{e}"
                    }
                }
                button { onclick: move |_| picker.set(false), "✕" }
            }
        }
    }
}

/// Ảnh từ kho blob, hiển thị bằng data URL.
#[component]
pub fn Photo(hash: String, class: String) -> Element {
    let data = use_memo(move || {
        let h = hash.clone();
        backend::store().get_blob(&h).ok().map(|b| {
            use base64::Engine;
            format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(b))
        })
    });
    match data() {
        Some(src) => rsx! { img { class: "{class}", src: "{src}" } },
        None => rsx! { div { class: "badge", "Ảnh chưa tải về (ảnh chỉ chuyển khi hai máy cùng WiFi)" } },
    }
}
