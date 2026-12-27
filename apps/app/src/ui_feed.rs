//! Bảng tin trận đấu (kiểu mạng xã hội) — LOCAL_FIRST mục 6.

use crate::card::{self, Bg, MiniCard, PlayerHero, Radar};
use crate::fun::{QuestCard, RivalTile};
use crate::game::{self, Ic, TierBadge, Who};
use crate::{Screen, backend, ctx, fmt, net};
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
    let _ = (c.tick)();
    let Some(me) = backend::identity().map(|i| i.account()) else { return rsx! {} };
    let invites: Vec<String> = st.pending_invites(&me).iter().map(|m| m.id.clone()).collect();
    // Trận của mình còn dang dở lên trước, để bấm vào làm tiếp.
    let mine_open = |m: &Match| {
        (m.owner == me || m.players().contains(&me)) && !matches!(m.phase, Phase::Settled | Phase::Confirmed | Phase::Cancelled)
    };
    let feed = st.feed(&me);
    let open: Vec<String> = feed.iter().filter(|m| mine_open(m) && !invites.contains(&m.id)).map(|m| m.id.clone()).collect();
    let rest: Vec<String> = feed.iter().filter(|m| !mine_open(m)).map(|m| m.id.clone()).collect();
    let peers = net::shared().peers.values().filter(|p| p.last_seen.elapsed().as_secs() < net::ALIVE_S && p.account != me.to_hex()).count();
    let rules = rating::Ruleset::v1();
    let head = st.head(&me, Kind::Singles, &rules);
    let board = st.leaderboard(&me, Kind::Singles, &rules);
    let place = board.iter().position(|b| b.0 == me).map_or(1, |i| i + 1);
    let mut friends = st.friends_of(&me);
    friends.sort_by_key(|p| std::cmp::Reverse(st.head(p, Kind::Singles, &rules).rating.max(st.head(p, Kind::Doubles, &rules).rating)));
    let skill = card::tally(&st, &me, &me).axes();
    let accent = card::photo(&backend::banner(&st, &me)).accent;
    rsx! {
        div { class: "topbar",
            div { class: "brand", "Badminton" b { "AI" } }
            button { class: "ghost small sync", onclick: move |_| { if crate::WEB { return c.go(Screen::Friends); } net::kick(); c.say("Đang tìm bạn bè trong WiFi để đồng bộ…") },
                i { class: if peers > 0 { "led on" } else { "led" } }
                if peers > 0 { "Đang nối {peers} máy" } else if crate::WEB { "Kết nối" } else { "Đồng bộ" }
            }
        }
        for mid in invites {
            InviteCard { key: "inv{mid}", mid: mid.clone() }
        }
        if !open.is_empty() {
            for mid in open { OpenRow { key: "open{mid}", mid: mid.clone() } }
        }
        div { class: "cols",
        div {
        PlayerHero { p: me }
        div { class: "tiles", style: "--me:{accent}",
            button { class: "tile play", onclick: move |_| c.go(Screen::NewMatch),
                Bg { k: "smash" }
                b { "Vào trận" }
                span { "Đơn hoặc đôi, xếp hạng hoặc giao hữu" }
                i { Ic { n: "play" } }
            }
            button { class: "tile", onclick: move |_| c.go(Screen::Ranking),
                span { class: "corner", TierBadge { ix: game::tier_ix(head.rating, head.games), size: 58 } }
                span { class: "place", "#{place}" }
                b { "Xếp hạng" }
                span { "trong {board.len()} người, đánh đơn" }
            }
            button { class: "tile", onclick: move |_| c.go(Screen::Profile),
                Radar { labels: card::REAL_AXES, v: skill, mini: true }
                b { "Chỉ số" }
                span { if let Some(o) = card::overall(&skill) { "Tổng {o}" } else { "Mở sau 2 trận" } }
            }
        }
        QuestCard {}
        RivalTile {}
        if !friends.is_empty() {
            h2 { "Đối thủ và đồng đội" }
            div { class: "roster", for p in friends { MiniCard { key: "{p}", p } } }
        }
        }
        div {
        h2 { "Lịch sử đấu" }
        if rest.is_empty() {
            div { class: "card empty",
                Ic { n: "play" }
                b { "Chưa có trận nào kết thúc" }
                p { class: "muted small", "Kết bạn ở tab Bạn bè rồi bấm Vào trận. Trận của bạn và của bạn bè sẽ hiện ở đây." }
            }
        }
        for mid in rest {
            MatchCard { key: "{mid}", mid: mid.clone() }
        }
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

#[component]
fn InviteCard(mid: String) -> Element {
    let c = ctx();
    let st = (c.st)();
    let Some(m) = st.matches.get(&mid) else { return rsx! {} };
    let owner = st.name(&m.owner);
    let (a, d) = (mid.clone(), mid.clone());
    rsx! {
        div { class: "invite",
            div { class: "row",
                Who { p: m.owner, size: 56, frame: "gold" }
                div { class: "grow",
                    div { class: "invite-t", "Đã tìm thấy trận" }
                    div { "{owner} mời bạn đánh " b { "{fmt::kind(m.kind).to_lowercase()}" } }
                    div { class: "muted small", "{ranked(m)}" }
                }
            }
            div { class: "row",
                button { class: "primary grow", onclick: move |_| { if c.act(Body::InviteAccepted { match_id: a.clone() }) { c.say("Đã vào phòng"); c.go(Screen::Match(a.clone())) } }, "Chấp nhận" }
                button { onclick: move |_| { c.act(Body::InviteDeclined { match_id: d.clone() }); }, "Từ chối" }
            }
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
    let side = |ids: Vec<badminton_core::AccountId>, won: bool, right: bool| {
        rsx! {
            div { class: if right { "side right" } else { "side" }, class: if won { "won" },
                div { class: "stack", for p in ids.iter() { Who { key: "{p}", p: *p, size: 40, frame: if right { "b" } else { "a" } } } }
                div { class: "nm", "{fmt::names(&st, &ids)}" }
            }
        }
    };
    rsx! {
        article { class: "match {edge}",
            div { class: "click", onclick: move |_| c.go(Screen::Match(open.clone())),
                div { class: "mh",
                    div {
                        match mine {
                            Some(true) => rsx! { span { class: "verdict", "Thắng" } },
                            Some(false) => rsx! { span { class: "verdict", "Bại" } },
                            None => rsx! { span { class: "pill {cls}", "{label}" } },
                        }
                        if let Some(d) = my_elo {
                            span { class: if d >= 0 { "elo-up" } else { "elo-down" }, if d >= 0 { "+{d} ELO" } else { "−{-d} ELO" } }
                        }
                    }
                    span { class: "muted small", "{fmt::kind(m.kind)} · {ranked(m)} · {when}" }
                }
                div { class: "vs",
                    {side(ta, winner == Some(scoring::Team::A), false)}
                    div { class: "mid",
                        if games.is_empty() { span { class: "vsword", "VS" } }
                        else {
                            div { class: "sets", "{sets.0}" i { ":" } "{sets.1}" }
                            div { class: "games", for (i, (a, b)) in games.iter().enumerate() { span { key: "{i}", "{a}-{b}" } } }
                        }
                    }
                    {side(tb, winner == Some(scoring::Team::B), true)}
                }
                if let Some(h) = cover { Photo { hash: h, class: "cover" } }
                div { class: "badges",
                    span { class: if m.has_video() { "badge on" } else { "badge" }, Ic { n: "camera" } if m.has_video() { "Có video" } else { "Chưa có video" } }
                    span { class: if m.analyzed() { "badge on" } else { "badge" }, Ic { n: "scan" } if m.analyzed() { "Đã phân tích" } else { "Chưa phân tích" } }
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
        Some(src) => rsx! { img { class: "{class}", style: "width:100%;border-radius:10px;margin-top:8px", src: "{src}" } },
        None => rsx! { div { class: "badge", "Ảnh chưa tải về (đồng bộ khi gặp chủ trận)" } },
    }
}
