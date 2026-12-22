//! Bảng tin trận đấu (kiểu mạng xã hội) — LOCAL_FIRST mục 6.

use crate::{Screen, backend, ctx, fmt};
use badminton_core::Body;
use badminton_core::event::Mode;
use badminton_core::state::Match;
use dioxus::prelude::*;
use std::time::Duration;

pub const REACTIONS: [&str; 6] = ["👍", "❤️", "🔥", "👏", "😮", "😂"];

#[component]
pub fn Feed() -> Element {
    let c = ctx();
    let st = (c.st)();
    let Some(me) = backend::identity().map(|i| i.account()) else { return rsx! {} };
    let invites: Vec<String> = st.pending_invites(&me).iter().map(|m| m.id.clone()).collect();
    let feed: Vec<String> = st.feed(&me).iter().map(|m| m.id.clone()).collect();
    rsx! {
        div { class: "row spread",
            h1 { "Bảng tin" }
            button { class: "ghost small", onclick: move |_| { if crate::WEB { return c.go(crate::Screen::Friends); } crate::net::kick(); c.say("Đang tìm bạn bè trong WiFi để đồng bộ…") }, if crate::WEB { "🔗 Kết nối" } else { "🔄 Đồng bộ" } }
        }
        for mid in invites {
            InviteCard { key: "inv{mid}", mid: mid.clone() }
        }
        if feed.is_empty() {
            div { class: "card",
                p { "Chưa có trận nào." }
                p { class: "muted small", "Kết bạn với người chơi ở tab Bạn bè (cùng WiFi), rồi bấm ➕ Tạo trận. Trận của bạn và của bạn bè sẽ hiện ở đây." }
            }
        }
        for mid in feed {
            MatchCard { key: "{mid}", mid: mid.clone() }
        }
    }
}

#[component]
fn InviteCard(mid: String) -> Element {
    let c = ctx();
    let st = (c.st)();
    let Some(m) = st.matches.get(&mid) else { return rsx! {} };
    let owner = st.display(&m.owner);
    let (a, d) = (mid.clone(), mid.clone());
    rsx! {
        div { class: "card", style: "border-color: var(--warn)",
            div { class: "row spread",
                b { "📨 Lời mời vào trận" }
                span { class: "pill warn", "{fmt::kind(m.kind)} · {ranked(m)}" }
            }
            p { class: "small", "{owner} mời bạn tham gia." }
            div { class: "row",
                button { class: "primary grow", onclick: move |_| { if c.act(Body::InviteAccepted { match_id: a.clone() }) { c.say("Đã tham gia trận") } }, "Tham gia" }
                button { class: "grow", onclick: move |_| { c.act(Body::InviteDeclined { match_id: d.clone() }); }, "Từ chối" }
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
        Some(t) => (fmt::names(&st, &t.a), fmt::names(&st, &t.b)),
        None => (st.name(&m.owner), m.invited.iter().map(|p| st.name(p)).collect::<Vec<_>>().join(", ")),
    };
    let winner = m.result.as_ref().map(|r| r.winner);
    let score = fmt::score(m);
    let mode = match m.mode {
        Mode::AutoRecord => "🎥 Quay",
        Mode::Referee => "🧑‍⚖️ Tự bấm điểm",
    };
    let video_badge = if m.has_video() { "🎥 Có video" } else { "🎥 Chưa có video" };
    let analysis_badge = if m.analyzed() { "🧠 Đã phân tích" } else { "🧠 Chưa phân tích" };
    let photos = m.photos.len();
    let cover = m.photos.first().map(|p| p.hash.clone());
    let my_elo = me.and_then(|me| m.elo.get(&me)).map(|l| l.delta);
    let open = mid.clone();
    let when = fmt::ago(m.created_ms);
    rsx! {
        div { class: "card",
            div { class: "click", onclick: move |_| c.go(Screen::Match(open.clone())),
                div { class: "row spread",
                    div { class: "row",
                        span { class: "avatar", "{st.avatar(&m.owner)}" }
                        div {
                            div { b { "{st.name(&m.owner)}" } }
                            div { class: "muted small", "{when} · {fmt::kind(m.kind)} · {ranked(m)} · {mode}" }
                        }
                    }
                    span { class: "pill {cls}", "{label}" }
                }
                div { class: "vs",
                    div { class: if winner == Some(scoring::Team::A) { "side win" } else { "side" }, "{ta}" }
                    div { class: "mid", "vs" }
                    div { class: if winner == Some(scoring::Team::B) { "side win right" } else { "side right" }, "{tb}" }
                }
                if !score.is_empty() { div { class: "score", "{score}" } }
                if let Some(d) = my_elo {
                    div { class: "small", style: "text-align:center",
                        "ELO của bạn: "
                        span { class: if d >= 0 { "elo-up" } else { "elo-down" }, if d >= 0 { "+{d}" } else { "{d}" } }
                    }
                }
                if let Some(h) = cover { Photo { hash: h, class: "cover" } }
                div { class: "badges",
                    span { class: if m.has_video() { "badge on" } else { "badge" }, "{video_badge}" }
                    span { class: if m.analyzed() { "badge on" } else { "badge" }, "{analysis_badge}" }
                    span { class: if photos > 0 { "badge on" } else { "badge" }, "📷 {photos} ảnh" }
                }
            }
            ReactionBar { mid: mid.clone() }
        }
    }
}

/// Hàng nút dưới mỗi trận: Cảm xúc (bấm = 👍, nhấn giữ 0.5 giây = chọn cảm xúc), Bình luận, Xem.
#[component]
pub fn ReactionBar(mid: String) -> Element {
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
                if total == 0 { "👍 Thích" }
                else if let Some(e) = &mine { "{e} {total}" }
                else { "{summary} {total}" }
            }
            button { onclick: move |_| c.go(Screen::Match(m2.clone())), "💬 {comments}" }
            button { onclick: move |_| c.go(Screen::Match(m3.clone())), "➡️ Xem" }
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
        None => rsx! { div { class: "badge", "📷 Ảnh chưa tải về (đồng bộ khi gặp chủ trận)" } },
    }
}
