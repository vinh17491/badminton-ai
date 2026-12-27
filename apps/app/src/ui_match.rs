//! Trang chi tiết trận: phòng chờ → xếp đội → thi đấu (bấm điểm / quay) → xác nhận → ELO,
//! rồi video, phân tích, bộ sưu tập ảnh, ghi chú, bình luận. LOCAL_FIRST mục 3, 5, 6, 10, 11.

use crate::analysis::{self, Job};
use crate::card::Bg;
use crate::fun;
use crate::game::{self, CourtArt, Ic, MatchFlow, ServeCourt, TierBadge, Who};
use crate::ui_feed::{Photo, ReactionBar, ranked};
use crate::{Ctx, Screen, backend, ctx, fmt};
use badminton_core::event::{Body, MatchResult, MediaRef, Mode, PhotoRef};
use badminton_core::identity::AccountId;
use badminton_core::state::{Match, Phase, State, valid_result};
use dioxus::prelude::*;
use scoring::{Court, Kind, Scoreboard, Setup, Team};
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[component]
pub fn MatchPage(mid: String) -> Element {
    let c = ctx();
    let st = (c.st)();
    let _ = (c.tick)();
    let Some(me) = backend::identity().map(|i| i.account()) else { return rsx! {} };
    let Some(m) = st.matches.get(&mid).cloned() else {
        return rsx! {
            button { class: "back", onclick: move |_| c.go(Screen::Feed), Ic { n: "back" } "Sảnh" }
            p { "Không tìm thấy trận." }
        };
    };
    let is_owner = m.owner == me;
    let keeping = is_owner && m.phase == Phase::Playing && m.mode == Mode::Referee;
    let (label, cls) = fmt::phase(&m);
    let mode = if m.mode == Mode::Referee { "Tự bấm điểm" } else { "Quay video" };
    rsx! {
        button { class: "back", onclick: move |_| c.go(Screen::Feed), Ic { n: "back" } "Sảnh" }
        // Đang bấm điểm thì bảng điểm lên đầu, mọi thứ khác nhường chỗ.
        if !keeping {
        Versus { m: Rc::new(m.clone()) }
        div { class: "infoline",
            span { class: "pill {cls}", "{label}" }
            span { class: "muted small", "{fmt::kind(m.kind)} · {ranked(&m)} · {mode} · {fmt::ago(m.created_ms)}" }
        }
        p { class: "muted small", "Chủ trận: {st.display(&m.owner)}" if !m.owner_plays { " (trọng tài)" } }
        Steps { phase: m.phase, ranked: m.ranked }
        ReactionBar { mid: mid.clone(), detail: false }
        if matches!(m.phase, Phase::Settled | Phase::Confirmed) {
            button { class: "primary big", onclick: { let m = m.clone(); move |_| fun::share_match(c, &m) }, Ic { n: "share" } "Khoe trận này" }
        }
        }

        match m.phase {
            Phase::Lobby => rsx! { Lobby { m: Rc::new(m.clone()) } },
            Phase::NeedTeams if is_owner => rsx! { TeamSetup { m: Rc::new(m.clone()) } },
            Phase::NeedTeams => rsx! { div { class: "card muted", "Đủ người. Chờ chủ trận xếp đội." } },
            Phase::Ready if is_owner => rsx! {
                div { class: "card",
                    p { "Đã xếp đội. Khi mọi người vào sân, bấm bắt đầu." }
                    button { class: "primary cta", onclick: { let id = mid.clone(); move |_| { c.act(Body::MatchStarted { match_id: id.clone() }); } }, Ic { n: "play" } "Bắt đầu trận" }
                    button { class: "big", onclick: { let m2 = m.clone(); move |_| reteam(c, &m2) }, Ic { n: "swap" } "Đổi bên giao cầu trước" }
                }
            },
            Phase::Ready => rsx! { div { class: "card muted", "Chờ chủ trận bắt đầu." } },
            Phase::Playing if is_owner && m.mode == Mode::Referee => rsx! { ScoreKeeper { m: Rc::new(m.clone()) } },
            Phase::Playing if is_owner => rsx! {
                Recorder { m: Rc::new(m.clone()) }
                ResultForm { m: Rc::new(m.clone()), revise: false }
            },
            Phase::Playing => rsx! { div { class: "card muted", "Trận đang diễn ra. Kết quả sẽ được gửi tới máy bạn để xác nhận." } },
            Phase::WaitingConfirm | Phase::Disputed => rsx! { Confirm { m: Rc::new(m.clone()) } },
            Phase::Settled => rsx! { EloTable { m: Rc::new(m.clone()) } },
            Phase::Confirmed => rsx! { div { class: "card small muted", "Mọi người đã xác nhận. Trận giao hữu không tính ELO." } },
            Phase::Cancelled => rsx! { div { class: "card muted", "Trận đã bị huỷ." } },
        }

        MatchFlow { m: Rc::new(m.clone()) }
        if m.result.is_some() || m.has_video() || !m.photos.is_empty() {
            Media { m: Rc::new(m.clone()) }
        }
        Note { m: Rc::new(m.clone()) }
        Comments { m: Rc::new(m.clone()) }
        if is_owner && !m.result_frozen() && m.phase != Phase::Cancelled {
            button { class: "danger big", onclick: { let id = mid.clone(); move |_| { if c.act(Body::MatchCancelled { match_id: id.clone() }) { c.say("Đã huỷ trận") } } }, "Huỷ trận" }
        }
    }
}

fn reteam(c: Ctx, m: &Match) {
    // Xếp lại: phát TeamsSet mặc định khác để chủ trận chọn lại ở màn hình xếp đội — đơn giản là
    // gửi lại cấu hình hiện tại đảo bên giao trước.
    if let Some(t) = &m.teams {
        c.act(Body::TeamsSet {
            match_id: m.id.clone(),
            team_a: t.a.clone(),
            team_b: t.b.clone(),
            first_server: t.first_server.other(),
            server_player: t.server_player,
            receiver_player: t.receiver_player,
        });
        c.say("Đã đổi bên giao cầu trước");
    }
}

/// Màn đối đầu: hai đội hai màu, tỷ số ở giữa.
#[component]
fn Versus(m: Rc<Match>) -> Element {
    let c = ctx();
    let st = (c.st)();
    let rules = rating::Ruleset::v1();
    let me = backend::identity().map(|i| i.account());
    let verdict = me.and_then(|me| game::won(&m, &me));
    let Some(t) = &m.teams else {
        // Chưa xếp đội: các ghế trong phòng chờ.
        let players = m.players();
        let n = players.len();
        return rsx! {
            div { class: "seats room", style: "--n:{n}",
                CourtArt {}
                for p in players {
                    {
                        let (cls, txt) = if p == m.owner { ("seat on", "Chủ trận") }
                            else if m.accepted.contains(&p) { ("seat on", "Sẵn sàng") }
                            else if m.declined.contains(&p) { ("seat no", "Từ chối") }
                            else { ("seat wait", "Đang chờ") };
                        rsx! {
                            div { key: "{p}", class: "{cls}",
                                Bg { k: backend::banner(&st, &p) }
                                Who { p, size: 42, frame: if cls == "seat on" { "gold" } else { "" } }
                                b { "{st.name(&p)}" }
                                span { class: "muted", "{txt}" }
                            }
                        }
                    }
                }
            }
        };
    };
    let winner = m.result.as_ref().map(|r| r.winner);
    let games = m.result.as_ref().map(|r| r.games.clone()).unwrap_or_default();
    let sets = (games.iter().filter(|(a, b)| a > b).count(), games.iter().filter(|(a, b)| b > a).count());
    let odds = if m.result.is_none() && m.ranked { game::odds(&st, &m) } else { None };
    let past = match (&t.a[..], &t.b[..], me) {
        ([a], [b], Some(me)) => Some(fun::duel(&st.feed(&me), a, b).score()).filter(|x| x.0 + x.1 > 0),
        _ => None,
    };
    let side = |ids: &[AccountId], team: Team| {
        let k = if team == Team::A { "a" } else { "b" };
        let lost = winner.is_some_and(|w| w != team);
        rsx! {
            div { class: "vside {k}", class: if lost { "lost" },
                for p in ids.iter() {
                    {
                        let h = st.head(p, m.kind, &rules);
                        rsx! {
                            div { key: "{p}", class: "vp",
                                Bg { k: backend::banner(&st, p) }
                                Who { p: *p, size: if ids.len() > 1 { 38 } else { 52 }, frame: "white" }
                                b { "{st.name(p)}" }
                                span { class: "small", "{fmt::tier(h.rating, h.games)} · {h.rating}" }
                            }
                        }
                    }
                }
            }
        }
    };
    rsx! {
        section { class: "versus",
            if verdict == Some(true) {
                div { class: "feathers", "aria-hidden": "true",
                    for i in 0..14 { i { key: "{i}", style: "left:{(i * 37 + 5) % 98}%;animation-delay:{(i * 53 % 17) as f32 / 10.0}s;--dx:{(i * 29 % 90) - 45}px;--r:{(i * 97 % 700) - 350}deg" } }
                }
            }
            if let Some(v) = verdict { div { class: if v { "banner win" } else { "banner loss" }, if v { "Chiến thắng" } else { "Thất bại" } } }
            div { class: if t.a.len() > 1 { "arena duo" } else { "arena" },
                {side(&t.a, Team::A)}
                div { class: "vmid",
                    if games.is_empty() { span { class: "vsword", "VS" } }
                    else { div { class: "sets", "{sets.0}" i { ":" } "{sets.1}" } }
                }
                {side(&t.b, Team::B)}
            }
            if !games.is_empty() {
                div { class: "setline", for (i, (a, b)) in games.iter().enumerate() { span { key: "{i}", small { "Ván {i + 1}" } "{a}-{b}" } } }
            }
            if let Some(o) = odds {
                div { class: "odds",
                    span { "{o}%" }
                    div { class: "oddsbar", i { style: "width:{o}%" } }
                    span { "{100 - o}%" }
                    small { "Cơ hội thắng theo ELO" }
                    if let Some((w, l)) = past { small { "Từng gặp nhau: {w} thắng, {l} thua" } }
                }
            }
        }
    }
}

/// Trận đang ở bước nào.
#[component]
fn Steps(phase: Phase, ranked: bool) -> Element {
    let at = match phase {
        Phase::Lobby => 0,
        Phase::NeedTeams => 1,
        Phase::Ready | Phase::Playing => 2,
        Phase::WaitingConfirm | Phase::Disputed => 3,
        Phase::Settled | Phase::Confirmed => 5,
        Phase::Cancelled => return rsx! {},
    };
    rsx! {
        div { class: "steps",
            for (i, t) in ["Phòng chờ", "Xếp đội", "Thi đấu", "Xác nhận", if ranked { "Tính ELO" } else { "Hoàn tất" }].into_iter().enumerate() {
                span { key: "{i}", class: if i < at { "done" } else if i == at { "now" } else { "" }, "{t}" }
            }
        }
    }
}

#[component]
fn Lobby(m: Rc<Match>) -> Element {
    let c = ctx();
    let me = backend::identity().map(|i| i.account());
    let invited_me = me.is_some_and(|me| m.invited.contains(&me));
    let joined = me.is_some_and(|me| m.accepted.contains(&me));
    let (a, d) = (m.id.clone(), m.id.clone());
    rsx! {
        div { class: "card",
            if invited_me && !joined {
                p { "Bạn được mời vào trận này." }
                div { class: "row",
                    button { class: "primary grow", onclick: move |_| { c.act(Body::InviteAccepted { match_id: a.clone() }); }, "Tham gia" }
                    button { class: "grow", onclick: move |_| { c.act(Body::InviteDeclined { match_id: d.clone() }); }, "Từ chối" }
                }
            } else {
                p { class: "muted small", "Chờ mọi người bấm Tham gia trên máy của họ. Hai máy cần cùng WiFi để lời mời và câu trả lời được chuyển đi" if crate::WEB { ", và đã nối với nhau ở tab Bạn bè." } else { " (tự động khi mở app)." } }
                if !m.declined.is_empty() {
                    p { class: "small", style: "color:var(--bad)", "Có người từ chối — huỷ trận và tạo trận mới với người khác." }
                }
            }
        }
    }
}

#[component]
fn TeamSetup(m: Rc<Match>) -> Element {
    let c = ctx();
    let st = (c.st)();
    let players = m.players();
    let mut pairing = use_signal(|| 0usize);
    let mut first = use_signal(|| Team::A);
    let mut server = use_signal(|| 0u8);
    let mut receiver = use_signal(|| 0u8);
    let pairings: Vec<(Vec<AccountId>, Vec<AccountId>)> = if m.kind == Kind::Singles {
        vec![(vec![players[0]], vec![players[1]])]
    } else {
        let p = &players;
        vec![
            (vec![p[0], p[1]], vec![p[2], p[3]]),
            (vec![p[0], p[2]], vec![p[1], p[3]]),
            (vec![p[0], p[3]], vec![p[1], p[2]]),
        ]
    };
    let (ta, tb) = pairings[pairing().min(pairings.len() - 1)].clone();
    let serving = if first() == Team::A { ta.clone() } else { tb.clone() };
    let receiving = if first() == Team::A { tb.clone() } else { ta.clone() };
    let doubles = m.kind == Kind::Doubles;
    let mid = m.id.clone();
    rsx! {
        div { class: "card",
            h3 { "Xếp đội" }
            if doubles {
                for (i, (a, b)) in pairings.iter().enumerate() {
                    button { key: "{i}", class: if pairing() == i { "pairing on" } else { "pairing" }, onclick: move |_| pairing.set(i),
                        span { class: "stack", for p in a.iter() { Who { key: "{p}", p: *p, size: 38, frame: "a" } } }
                        span { "{fmt::names(&st, a)}" }
                        b { "vs" }
                        span { "{fmt::names(&st, b)}" }
                        span { class: "stack", for p in b.iter() { Who { key: "{p}", p: *p, size: 38, frame: "b" } } }
                    }
                }
            } else {
                p { class: "muted small", "Chọn người giao cầu trước rồi bắt đầu." }
            }
            label { "Giao cầu trước (tung cầu)" }
            div { class: "seg",
                button { class: if first() == Team::A { "on" } else { "" }, onclick: move |_| first.set(Team::A), "{fmt::names(&st, &ta)}" }
                button { class: if first() == Team::B { "on" } else { "" }, onclick: move |_| first.set(Team::B), "{fmt::names(&st, &tb)}" }
            }
            if doubles {
                label { "Người giao đầu tiên" }
                div { class: "seg",
                    for (i, p) in serving.iter().enumerate() {
                        button { key: "{p}", class: if server() as usize == i { "on" } else { "" }, onclick: move |_| server.set(i as u8), "{st.name(p)}" }
                    }
                }
                label { "Người nhận đầu tiên" }
                div { class: "seg",
                    for (i, p) in receiving.iter().enumerate() {
                        button { key: "{p}", class: if receiver() as usize == i { "on" } else { "" }, onclick: move |_| receiver.set(i as u8), "{st.name(p)}" }
                    }
                }
            }
            button {
                class: "primary big",
                onclick: move |_| {
                    let ok = c.act(Body::TeamsSet {
                        match_id: mid.clone(),
                        team_a: ta.clone(),
                        team_b: tb.clone(),
                        first_server: first(),
                        server_player: if doubles { server() } else { 0 },
                        receiver_player: if doubles { receiver() } else { 0 },
                    });
                    if ok { c.say("Đã xếp đội") }
                },
                "Xác nhận xếp đội"
            }
        }
    }
}

fn setup_of(m: &Match) -> Option<Setup> {
    let t = m.teams.as_ref()?;
    Some(Setup {
        format: m.format,
        first_server: t.first_server,
        first_server_player: t.server_player,
        first_receiver_player: t.receiver_player,
    })
}

fn load_board(m: &Match) -> Option<Scoreboard> {
    let key = format!("score:{}", m.id);
    if let Some(j) = backend::store().kv_get(&key).ok().flatten()
        && let Ok(b) = serde_json::from_str::<Scoreboard>(&j)
    {
        return Some(b);
    }
    Scoreboard::new(setup_of(m)?).ok()
}

fn save_board(mid: &str, b: &Scoreboard) {
    let _ = backend::store().kv_set(&format!("score:{mid}"), &serde_json::to_string(b).unwrap_or_default());
}

/// Bảng bấm điểm cho trọng tài (luật BWF trong crate `scoring`). Bản nháp lưu sau mỗi điểm.
#[component]
fn ScoreKeeper(m: Rc<Match>) -> Element {
    let c = ctx();
    let st = (c.st)();
    let mm = m.clone();
    let mut board = use_signal(move || load_board(&mm));
    let Some(b) = board() else { return rsx! { div { class: "card", "Chưa xếp đội." } } };
    let s = b.state();
    let t = m.teams.clone().unwrap();
    let name_of = |team: Team, idx: u8| -> String {
        let v = if team == Team::A { &t.a } else { &t.b };
        v.get(idx as usize).map(|p| st.name(p)).unwrap_or_default()
    };
    let server = name_of(s.server, s.server_player);
    let receiver = name_of(s.server.other(), s.receiver_player);
    let court = if s.serve_court == Court::Right { "ô phải" } else { "ô trái" };
    // Điểm quyết định: thử cộng một điểm cho từng bên xem ván/trận có kết thúc không.
    let clutch = [Team::A, Team::B].into_iter().find_map(|t| {
        let mut x = b.clone();
        let n = x.point(t).ok()?;
        if n.winner.is_some() { Some((t, "Điểm quyết định trận")) }
        else if n.finished_games.len() > s.finished_games.len() { Some((t, "Điểm quyết định ván")) }
        else { None }
    });
    let run = b.rallies.iter().rev().take_while(|w| Some(*w) == b.rallies.last()).count();
    let (ga, gb) = s.games_won();
    let mid = m.id.clone();
    let doubles = m.kind == Kind::Doubles;
    let names = [fmt::names(&st, &t.a), fmt::names(&st, &t.b)].map(|n| n.replace(" & ", " và "));
    let point = move |team: Team| {
        let mut bb = board().unwrap();
        let old = bb.state();
        if let Ok(s) = bb.point(team) {
            save_board(&mid, &bb);
            board.set(Some(bb));
            fun::play(if s.winner.is_some() { "win" } else if s.finished_games.len() > old.finished_games.len() { "game" } else { "hit" });
            fun::say(&fun::call(&old, &s, &names[usize::from(team == Team::B)]));
        }
    };
    let mid2 = m.id.clone();
    let mid3 = m.id.clone();
    let mut p1 = point.clone();
    let mut p2 = point;
    rsx! {
        div { class: "keeper",
            div { class: "row spread",
                b { class: "kt", if s.winner.is_some() { "Kết thúc" } else { "Ván {s.game_number()}" } }
                div { class: "games", for (i, (a, b)) in s.finished_games.iter().enumerate() { span { key: "{i}", "{a}-{b}" } } }
                b { class: "kt", "{ga} : {gb}" }
            }
            div { class: "board",
                button { class: "a", class: if s.server == Team::A && s.winner.is_none() { "serving" }, disabled: s.winner.is_some(), onclick: move |_| p1(Team::A),
                    span { class: "nm", {fmt::names(&st, &t.a)} }
                    span { class: "pts", key: "a{s.score.0}", "{s.score.0}" }
                    span { class: "small", if s.server == Team::A { "Giao cầu" } else { "Chạm +1" } }
                }
                button { class: "b", class: if s.server == Team::B && s.winner.is_none() { "serving" }, disabled: s.winner.is_some(), onclick: move |_| p2(Team::B),
                    span { class: "nm", {fmt::names(&st, &t.b)} }
                    span { class: "pts", key: "b{s.score.1}", "{s.score.1}" }
                    span { class: "small", if s.server == Team::B { "Giao cầu" } else { "Chạm +1" } }
                }
            }
            if s.winner.is_none() {
                div { class: "callout",
                    if s.change_ends { span { class: "hot", Ic { n: "swap" } "Đổi sân" } }
                    if let Some((w, txt)) = clutch { span { class: "hot", "{txt}: " {fmt::names(&st, if w == Team::A { &t.a } else { &t.b })} } }
                    else if run >= 3 { span { Ic { n: "fire" } {fmt::names(&st, if b.rallies.last() == Some(&Team::A) { &t.a } else { &t.b })} " ghi {run} điểm liền" } }
                }
                ServeCourt { server: s.server, court: s.serve_court, from: server.clone(), to: receiver.clone() }
                p { class: "small center", b { "{server}" } " giao từ {court}" if doubles { " cho " b { "{receiver}" } } }
            }
            button { class: "big", disabled: b.rallies.is_empty(), onclick: move |_| {
                let mut bb = board().unwrap();
                bb.undo();
                fun::play("undo");
                save_board(&mid2, &bb);
                board.set(Some(bb));
            }, Ic { n: "undo" } "Hoàn tác điểm vừa bấm" }
            fun::SoundToggles {}
            if let Some(w) = s.winner {
                div { style: "margin-top:10px",
                    p { class: "center", "Thắng: " b { {fmt::names(&st, if w == Team::A { &t.a } else { &t.b })} } }
                    button { class: "primary cta", onclick: move |_| {
                        let bb = board().unwrap();
                        let s = bb.state();
                        let result = MatchResult { games: s.finished_games.clone(), winner: w, rallies: Some(bb.rallies.clone()) };
                        if c.act(Body::MatchFinished { match_id: mid3.clone(), result }) {
                            let _ = backend::store().kv_del(&format!("score:{}", mid3));
                            c.say("Đã lưu kết quả — gửi tới mọi người để xác nhận");
                        }
                    }, "Lưu kết quả & gửi xác nhận" }
                }
            }
        }
    }
}

/// Nhập tỷ số tay (chế độ Quay video, hoặc khi sửa kết quả).
#[component]
fn ResultForm(m: Rc<Match>, revise: bool) -> Element {
    let c = ctx();
    let st = (c.st)();
    let mut g = use_signal(|| vec![(String::new(), String::new()); 3]);
    let Some(t) = m.teams.clone() else { return rsx! {} };
    let games: Vec<(u8, u8)> = g()
        .iter()
        .filter_map(|(a, b)| Some((a.trim().parse::<u8>().ok()?, b.trim().parse::<u8>().ok()?)))
        .collect();
    let wa = games.iter().filter(|(a, b)| a > b).count();
    let wb = games.len() - wa;
    let winner = if wa > wb { Team::A } else { Team::B };
    let result = MatchResult { games: games.clone(), winner, rallies: None };
    let ok = valid_result(&m.format, &result);
    let mid = m.id.clone();
    let rev = m.result_rev + 1;
    rsx! {
        div { class: "card",
            h3 { if revise { "Sửa kết quả" } else { "Nhập tỷ số sau khi quay xong" } }
            div { class: "row small muted",
                span { class: "grow", {fmt::names(&st, &t.a)} }
                span { class: "grow", style: "text-align:right", {fmt::names(&st, &t.b)} }
            }
            for i in 0..3usize {
                div { class: "row", key: "{i}", style: "margin:4px 0",
                    span { class: "muted small", style: "width:52px", "Ván {i + 1}" }
                    input { r#type: "number", inputmode: "numeric", value: "{g()[i].0}", oninput: move |e| { let mut v = g(); v[i].0 = e.value(); g.set(v) } }
                    span { "-" }
                    input { r#type: "number", inputmode: "numeric", value: "{g()[i].1}", oninput: move |e| { let mut v = g(); v[i].1 = e.value(); g.set(v) } }
                }
            }
            if !games.is_empty() && !ok {
                p { class: "small", style: "color:var(--warn)", "Tỷ số chưa đúng luật (ván tới 21, hơn 2 điểm, tối đa 30; thắng 2/3 ván)." }
            }
            button { class: "primary big", disabled: !ok, onclick: move |_| {
                let body = if revise {
                    Body::ResultRevised { match_id: mid.clone(), rev, result: result.clone() }
                } else {
                    Body::MatchFinished { match_id: mid.clone(), result: result.clone() }
                };
                if c.act(body) { c.say("Đã gửi kết quả — chờ mọi người xác nhận") }
            }, if revise { "Gửi kết quả đã sửa" } else { "Lưu kết quả & gửi xác nhận" } }
        }
    }
}

#[component]
fn Confirm(m: Rc<Match>) -> Element {
    let c = ctx();
    let st = (c.st)();
    let me = backend::identity().map(|i| i.account()).unwrap();
    let is_player = m.players().contains(&me);
    let confirmed = m.confirmations.get(&me).is_some_and(|v| !v.is_empty());
    let stale = m.stale.contains(&me);
    let mut reason = use_signal(String::new);
    let mut disputing = use_signal(|| false);
    let mut revising = use_signal(|| false);
    let rules = rating::Ruleset::v1();
    let head = st.head(&me, m.kind, &rules);
    let (based_on, rating, games) = (head.last.cloned(), head.rating, head.games);
    let (mid, mid2) = (m.id.clone(), m.id.clone());
    let rev = m.result_rev;
    rsx! {
        div { class: "card",
            h3 { "Xác nhận kết quả" }
            div { class: "list",
                for p in m.players() {
                    div { class: "item", key: "{p}",
                        Who { p, size: 34 }
                        span { class: "grow nm", "{st.name(&p)}" }
                        if let Some(r) = m.disputes.get(&p) { span { class: "pill bad", "{r}" } }
                        else if m.stale.contains(&p) { span { class: "pill warn", "Cần xác nhận lại" } }
                        else if m.confirmations.contains_key(&p) { span { class: "pill ok", "Đã xác nhận" } }
                        else { span { class: "pill muted", "Chưa xác nhận" } }
                    }
                }
            }
            if m.ranked { p { class: "muted small", "Trận xếp hạng chỉ tính ELO khi TẤT CẢ người chơi xác nhận. Sau đó tỷ số bị khoá." } }
            if is_player && (!confirmed || stale) && !disputing() {
                if stale { p { class: "small", style: "color:var(--warn)", "ELO của bạn đã thay đổi từ trận khác (ví dụ xác nhận trên máy khác). Hãy xác nhận lại." } }
                div { class: "row",
                    button { class: "primary grow", onclick: move |_| {
                        let body = Body::ResultConfirmed { match_id: mid.clone(), result_rev: rev, based_on: based_on.clone(), rating, games, ruleset: 1 };
                        if c.act(body) { c.say("Đã xác nhận") }
                    }, Ic { n: "check" } "Đúng, xác nhận" }
                    button { class: "danger grow", onclick: move |_| disputing.set(true), "Không đúng" }
                }
            }
            if disputing() {
                label { "Sai ở đâu?" }
                input { value: "{reason}", placeholder: "Ví dụ: ván 2 là 19-21", oninput: move |e| reason.set(e.value()) }
                div { class: "row", style: "margin-top:8px",
                    button { class: "danger grow", onclick: move |_| {
                        let r = if reason().trim().is_empty() { "Sai tỷ số".to_string() } else { reason() };
                        if c.act(Body::ResultDisputed { match_id: mid2.clone(), result_rev: rev, reason: r }) { disputing.set(false) }
                    }, "Gửi tranh chấp" }
                    button { class: "grow", onclick: move |_| disputing.set(false), "Thôi" }
                }
            }
            if m.owner == me && !m.result_frozen() {
                button { class: "big", onclick: move |_| revising.set(!revising()), if revising() { "Đóng sửa kết quả" } else { "Sửa kết quả" } }
            }
        }
        if revising() { ResultForm { m: m.clone(), revise: true } }
    }
}

#[component]
fn EloTable(m: Rc<Match>) -> Element {
    let c = ctx();
    let st = (c.st)();
    rsx! {
        div { class: "card",
            h3 { "Thay đổi ELO ({fmt::kind(m.kind)})" }
            for (p, l) in m.elo.iter() {
                {
                    let ix = game::tier_ix(l.after, l.games_after);
                    let up = ix > game::tier_ix(l.before, l.games_after.saturating_sub(1));
                    rsx! {
                        div { key: "{p}", class: "elorow",
                            Who { p: *p, size: 42 }
                            div { class: "grow",
                                div { class: "nm", "{st.name(p)}" if up { span { class: "pill gold", "Lên hạng" } } }
                                div { class: "muted small", "{fmt::tier(l.after, l.games_after)}" }
                            }
                            TierBadge { ix, size: 40 }
                            div { class: "elonum", b { class: "num", "{l.after}" } span { class: if l.delta >= 0 { "elo-up" } else { "elo-down" }, if l.delta >= 0 { "+{l.delta}" } else { "−{-l.delta}" } } }
                        }
                    }
                }
            }
            p { class: "muted small", "Kết quả đã khoá. Ai cũng kiểm tra lại được phép tính từ sổ ELO." }
        }
    }
}

/// Dấu vân tay video: BLAKE3 của 4 MB đầu + kích thước (băm cả file vài GB sẽ chậm).
fn fingerprint(p: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(p)?;
    let len = f.metadata()?.len();
    let mut buf = vec![0u8; 4 << 20];
    let n = f.read(&mut buf)?;
    let mut h = blake3::Hasher::new();
    h.update(&buf[..n]);
    h.update(&len.to_le_bytes());
    Ok(h.finalize().to_hex().to_string())
}

/// Gắn video vào trận (chỉ chủ trận). File tạm của hệ thống (camera) được chép vào thư mục app.
async fn attach_video(c: Ctx, mid: String, file: dioxus::html::FileData) {
    let path = file.path();
    let in_temp = {
        let s = path.to_string_lossy().to_lowercase();
        s.is_empty() || s.contains("cache") || s.contains("tmp") || s.contains("temp")
    };
    let final_path: PathBuf = if path.is_file() && !in_temp {
        path
    } else {
        let dest = backend::store().videos_dir().join(format!("{mid}.mp4"));
        let ok = if path.is_file() {
            std::fs::copy(&path, &dest).is_ok()
        } else {
            match file.read_bytes().await {
                Ok(b) => std::fs::write(&dest, &b).is_ok(),
                Err(_) => false,
            }
        };
        if !ok {
            c.say("Không đọc được video");
            return;
        }
        dest
    };
    let hash = match fingerprint(&final_path) {
        Ok(h) => h,
        Err(e) => {
            c.say(format!("Không đọc được video: {e}"));
            return;
        }
    };
    let _ = backend::store().set_local_video(&mid, &final_path);
    // Cùng video đã gắn ở máy khác (ví dụ điện thoại) → chỉ liên kết file trên máy này.
    let same = backend::build_state().matches.get(&mid).and_then(|m| m.video.as_ref()).is_some_and(|v| v.hash == hash);
    if same {
        c.say("Đã liên kết video trên máy này — bấm “Phân tích” khi bạn muốn.");
        c.refresh();
        return;
    }
    let source = if cfg!(any(target_os = "android", target_os = "ios")) { "Điện thoại" } else { "Máy tính" };
    if c.act(Body::VideoAttached { match_id: mid, hash, duration_s: 0.0, source: source.into() }) {
        c.say("Đã thêm video. Video KHÔNG tự phân tích — bấm “Phân tích” khi bạn muốn.");
    }
}

/// Quay video (chế độ Quay): mở camera của máy. Lúc quay app ở trạng thái `Recording` → mọi
/// yêu cầu phân tích bị từ chối.
#[component]
fn Recorder(m: Rc<Match>) -> Element {
    let c = ctx();
    let _ = (c.tick)();
    let recording = backend::activity().as_ref().is_some_and(|a| a.is_recording());
    let mid = m.id.clone();
    let mid2 = m.id.clone();
    let mid3 = m.id.clone();
    if m.has_video() {
        return rsx! { div { class: "card small", "Đã có video trận. Nhập tỷ số bên dưới để kết thúc trận." } };
    }
    if crate::WEB {
        return rsx! { div { class: "card small", "Quay bằng app Camera của điện thoại, xong quay lại đây nhập tỷ số." } };
    }
    rsx! {
        div { class: "card",
            h3 { "Quay trận" }
            p { class: "muted small", "Đặt máy trên chân máy phía sau đường biên cuối, thấy cả sân. Lúc quay app không chạy AI." }
            label { class: "btn file-btn primary",
                if recording { "Đang quay… (dừng quay trong camera)" } else { "Bắt đầu quay" }
                input {
                    r#type: "file", accept: VIDEO_ACCEPT, capture: "environment",
                    onclick: move |_| {
                        if let Some(a) = backend::activity().as_mut() { let _ = a.start_recording(mid.clone()); }
                    },
                    onchange: move |e| {
                        if let Some(a) = backend::activity().as_mut() { let _ = a.stop_recording(); }
                        if let Some(f) = e.files().into_iter().next() {
                            let mid = mid2.clone();
                            spawn(async move { attach_video(c, mid, f).await });
                        }
                    }
                }
            }
            if recording {
                button { class: "big", onclick: move |_| { if let Some(a) = backend::activity().as_mut() { let _ = a.stop_recording(); } let _ = &mid3; c.refresh(); }, "Huỷ quay" }
            }
        }
    }
}

#[component]
fn Media(m: Rc<Match>) -> Element {
    let c = ctx();
    let st = (c.st)();
    let _ = (c.tick)();
    let me = backend::identity().map(|i| i.account()).unwrap();
    let is_owner = m.owner == me;
    let local = backend::store().local_video(&m.id).ok().flatten();
    let job = analysis::job();
    let mut gpu = use_signal(|| true);
    let mid = m.id.clone();
    let job_here = match &job {
        Job::Running { match_id, .. } | Job::Done { match_id, .. } | Job::Failed { match_id, .. } => match_id == &m.id,
        Job::Idle => false,
    };
    let status = match (m.has_video(), m.analyzed()) {
        (true, true) => "Có video · Đã phân tích",
        (true, false) => "Có video · Chưa phân tích",
        (false, true) => "Đã phân tích · Video đã xoá",
        (false, false) => "Chưa có video",
    };
    rsx! {
        h2 { "Video và phân tích" }
        div { class: "card",
            div { class: "row spread",
                span { class: "small", "{status}" }
                if !m.photos.is_empty() { span { class: "badge on", "{m.photos.len()} ảnh" } }
            }
            if crate::WEB && is_owner && !m.has_video() {
                p { class: "muted small", "Bản web chưa thêm và phân tích video được. Hãy quay bằng app Camera và giữ video trong Ảnh." }
            }
            if !crate::WEB && is_owner && !m.has_video() && m.result.is_some() {
                p { class: "muted small", "Quay bằng máy khác có camera tốt hơn? Chép video vào máy này rồi thêm vào trận." }
                label { class: "btn file-btn", "Thêm video trận đấu"
                    input { r#type: "file", accept: VIDEO_ACCEPT, onchange: move |e| {
                        if let Some(f) = e.files().into_iter().next() {
                            let mid = mid.clone();
                            spawn(async move { attach_video(c, mid, f).await });
                        }
                    } }
                }
            }
            if is_owner && m.has_video() && local.is_none() {
                p { class: "muted small", "Video gốc nằm trên máy khác của bạn (video gốc không được đồng bộ)." }
                if analysis::supported() {
                    p { class: "muted small", "Đã chép video sang máy này? Chọn file để phân tích tại đây." }
                    label { class: "btn file-btn", "Chọn file video trên máy này"
                        input { r#type: "file", accept: VIDEO_ACCEPT, onchange: {
                            let mid = m.id.clone();
                            move |e: FormEvent| {
                                if let Some(f) = e.files().into_iter().next() {
                                    let mid = mid.clone();
                                    spawn(async move { attach_video(c, mid, f).await });
                                }
                            }
                        } }
                    }
                }
            }
            if is_owner && m.has_video() {
                if let Some(v) = local.clone() {
                    p { class: "muted small", "File: {v.display()}" }
                    if analysis::supported() {
                        if !job_here || matches!(job, Job::Failed { .. }) {
                            label { class: "row small", style: "margin:6px 0",
                                input { r#type: "checkbox", style: "width:auto", checked: gpu(), onchange: move |e| gpu.set(e.checked()) }
                                "Dùng GPU nếu có"
                            }
                            button { class: "primary big", disabled: matches!(job, Job::Running { .. }), onclick: {
                                let mid = m.id.clone();
                                let v = v.clone();
                                let m2 = m.clone();
                                move |_| match analysis::start(mid.clone(), v.clone(), gpu(), m2.kind == Kind::Doubles) {
                                    Ok(()) if analysis::work_dir(&mid).join("court.json").is_file() => c.say("Đang phân tích bằng góc sân đã bấm lần trước."),
                                    Ok(()) => c.say("Một cửa sổ sẽ mở: bấm 4 góc sân ĐÔI theo thứ tự gần-trái, gần-phải, xa-phải, xa-trái rồi nhấn Enter."),
                                    Err(e) => c.say(e),
                                }
                            }, if m.analyzed() { "Phân tích lại" } else { "Phân tích video" } }
                        }
                    } else {
                        p { class: "muted small", "Phân tích chạy trên máy tính (trạm phân tích): đăng nhập cùng tài khoản trên laptop bằng 12 từ, chép video sang rồi bấm Phân tích ở đó." }
                    }
                }
            }
            if job_here {
                match job.clone() {
                    Job::Running { step, progress, .. } => rsx! {
                        p { class: "small", "{step}" }
                        div { class: "progress", div { style: "width:{progress * 100.0}%" } }
                        p { class: "muted small", "Có thể dùng app bình thường. Bắt đầu quay trận khác sẽ tạm dừng phân tích." }
                    },
                    Job::Failed { error, .. } => rsx! { p { class: "small", style: "color:var(--bad)", "{error}" } },
                    Job::Done { dir, .. } => rsx! { PhotoPicker { m: m.clone(), dir: dir.to_string_lossy().to_string() } },
                    Job::Idle => rsx! {},
                }
            } else if is_owner && local.is_some() {
                if let Some(prev) = analysis::previous(&m.id) {
                    PhotoPicker { m: m.clone(), dir: prev.to_string_lossy().to_string() }
                }
            }
            if let Some(a) = &m.analysis { AnalysisView { summary: a.to_string() } }
        }
        if !m.photos.is_empty() {
            h2 { "Bộ sưu tập trận" }
            div { class: "gallery",
                for p in m.photos.iter() {
                    div { class: "ph", key: "{p.hash}",
                        Photo { hash: p.hash.clone(), class: "" }
                        div { class: "cap", "{p.caption}" }
                        if is_owner {
                            button { class: "ghost small", onclick: {
                                let (mid, h) = (m.id.clone(), p.hash.clone());
                                move |_| { if c.act(Body::MediaDeleted { match_id: mid.clone(), media: MediaRef::Photo(h.clone()) }) { backend::store().delete_blob(&h); } }
                            }, Ic { n: "trash" } "Xoá ảnh" }
                        }
                    }
                }
            }
            p { class: "muted small", "Ai xem được trận (người chơi và bạn bè của họ) đều xem được bộ sưu tập này. Mỗi trận một bộ riêng." }
        }
        if is_owner && m.has_video() && !local.is_none() && m.analyzed() && !job_here {
            button { class: "danger big", onclick: {
                let mid = m.id.clone();
                move |_| delete_video(c, &mid)
            }, Ic { n: "trash" } "Xoá video gốc (giữ ảnh)" }
        }
        { let _ = &st; rsx! {} }
    }
}

fn delete_video(c: Ctx, mid: &str) {
    let local = backend::store().local_video(mid).ok().flatten();
    let inside = local.as_ref().is_some_and(|p| p.starts_with(backend::store().videos_dir()));
    let _ = backend::store().remove_local_video(mid);
    let _ = std::fs::remove_dir_all(analysis::work_dir(mid));
    analysis::reset();
    if c.act(Body::MediaDeleted { match_id: mid.to_string(), media: MediaRef::Video }) {
        if inside || local.is_none() {
            c.say("Đã xoá video, giữ lại các ảnh đã chọn.");
        } else {
            c.say(format!("Đã gỡ video khỏi trận. File gốc bạn chọn vẫn ở {} — tự xoá nếu muốn.", local.unwrap().display()));
        }
    }
}

#[component]
fn AnalysisView(summary: String) -> Element {
    let v: serde_json::Value = serde_json::from_str(&summary).unwrap_or_default();
    let players = v["players"].as_array().cloned().unwrap_or_default();
    rsx! {
        h3 { "Di chuyển" }
        table {
            tr { th { "Người" } th { "Quãng đường" } th { "TB" } th { "Nhanh nhất" } }
            for (i, p) in players.iter().enumerate() {
                tr { key: "{i}",
                    td { "{p[\"id\"]} ({p[\"side\"].as_str().unwrap_or(\"\")})" }
                    if p["status"].as_str() == Some("measured") {
                        td { "{p[\"distance_m\"].as_f64().unwrap_or(0.0):.0} m" }
                        td { "{p[\"avg_speed\"].as_f64().unwrap_or(0.0):.1} m/s" }
                        td { "{p[\"max_speed\"].as_f64().unwrap_or(0.0):.1} m/s" }
                    } else {
                        td { colspan: "3", class: "muted small", "Không đủ dữ liệu — {p[\"reason\"].as_str().unwrap_or(\"\")}" }
                    }
                }
            }
        }
        p { class: "muted small", "Đo từ video bằng AI trên máy. Kết quả là ước lượng; phần nào không đủ dữ liệu sẽ ghi rõ thay vì đoán." }
    }
}

/// Chọn ảnh đáng lưu: ảnh được gợi ý đã chọn sẵn. Lưu xong hỏi xoá video hay chọn tiếp.
#[component]
fn PhotoPicker(m: Rc<Match>, dir: String) -> Element {
    let c = ctx();
    let d = PathBuf::from(&dir);
    let dd = d.clone();
    let sugg = use_memo(move || analysis::suggestions(&dd));
    let mut sel = use_signal(move || {
        analysis::suggestions(&PathBuf::from(&dir)).iter().enumerate().filter(|(_, s)| s.recommended).map(|(i, _)| i).collect::<Vec<_>>()
    });
    let mut saved = use_signal(Vec::<String>::new);
    let mut ask_delete = use_signal(|| false);
    let list = sugg();
    let n = sel().len();
    let mid = m.id.clone();
    let mid2 = m.id.clone();
    let d2 = d.clone();
    rsx! {
        h3 { "Chọn ảnh muốn giữ ({n} đã chọn)" }
        p { class: "muted small", "Ảnh có nhãn Gợi ý là khoảnh khắc đáng xem app gợi ý. Chạm để chọn/bỏ. Thay vì giữ cả video nặng, app chỉ lưu các ảnh bạn chọn." }
        div { class: "gallery",
            for (i, s) in list.iter().enumerate() {
                {
                    let on = sel().contains(&i);
                    let done = saved().contains(&s.file);
                    let src = image_data(&d.join(&s.file));
                    rsx! {
                        div { class: if on { "ph sel" } else { "ph" }, key: "{i}",
                            onclick: move |_| { let mut v = sel(); if let Some(k) = v.iter().position(|x| *x == i) { v.remove(k); } else { v.push(i); } sel.set(v) },
                            img { src: "{src}" }
                            if s.recommended { span { class: "rec", "Gợi ý" } }
                            if on { span { class: "tick", Ic { n: "check" } } }
                            div { class: "cap", if done { "Đã lưu: " } "{s.caption}" }
                        }
                    }
                }
            }
        }
        button { class: "primary big", disabled: n == 0, onclick: move |_| {
            let mut photos = Vec::new();
            let mut files = saved();
            for &i in sel().iter() {
                let Some(s) = sugg().get(i).cloned() else { continue };
                if files.contains(&s.file) { continue; }
                let Ok(bytes) = std::fs::read(d2.join(&s.file)) else { continue };
                let Ok(hash) = backend::store().put_blob(&bytes) else { continue };
                photos.push(PhotoRef { hash, t: s.t, caption: s.caption.clone() });
                files.push(s.file.clone());
            }
            let count = photos.len();
            if count > 0 && c.act(Body::PhotosPublished { match_id: mid.clone(), photos }) {
                c.act(Body::AnalysisCompleted { match_id: mid.clone(), summary: analysis::summary(&d2) });
                saved.set(files);
                sel.set(vec![]);
                ask_delete.set(true);
            }
        }, "Lưu {n} ảnh vào bộ sưu tập" }
        if ask_delete() {
            div { class: "modal-bg",
                div { class: "modal",
                    h3 { "Đã lưu {saved().len()} ảnh" }
                    p { "Bạn đã chọn xong ảnh. Xoá video gốc để giải phóng bộ nhớ máy, hay tiếp tục chọn ảnh?" }
                    button { class: "danger big", onclick: move |_| { ask_delete.set(false); delete_video(c, &mid2) }, "Xoá video" }
                    button { class: "big", onclick: move |_| ask_delete.set(false), "Tiếp tục chọn ảnh" }
                }
            }
        }
    }
}

/// iPhone quay ra .mov; trên Windows hộp chọn file chỉ lọc theo đuôi nên phải liệt kê đủ.
const VIDEO_ACCEPT: &str = "video/*,.mp4,.mov,.m4v,.mkv,.avi,.webm,.3gp";

fn image_data(p: &Path) -> String {
    use base64::Engine;
    std::fs::read(p)
        .map(|b| format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(b)))
        .unwrap_or_default()
}

#[component]
fn Note(m: Rc<Match>) -> Element {
    let c = ctx();
    let me = backend::identity().map(|i| i.account());
    let is_owner = me == Some(m.owner);
    let init = m.note.clone();
    let mut text = use_signal(move || init.clone());
    let mut editing = use_signal(|| false);
    if !is_owner && m.note.is_empty() {
        return rsx! {};
    }
    let mid = m.id.clone();
    rsx! {
        h2 { "Ghi chú" }
        div { class: "card",
            if editing() {
                textarea { value: "{text}", oninput: move |e| text.set(e.value()) }
                button { class: "primary big", onclick: move |_| { if c.act(Body::MatchNoteEdited { match_id: mid.clone(), note: text() }) { editing.set(false) } }, "Lưu ghi chú" }
            } else {
                p { class: "small", if m.note.is_empty() { "Chưa có ghi chú." } else { "{m.note}" } }
                if is_owner { button { onclick: move |_| editing.set(true), Ic { n: "edit" } "Sửa" } }
            }
        }
    }
}

#[component]
fn Comments(m: Rc<Match>) -> Element {
    let c = ctx();
    let st: Rc<State> = (c.st)();
    let mut text = use_signal(String::new);
    let mid = m.id.clone();
    rsx! {
        h2 { "Bình luận ({m.comments.len()})" }
        div { class: "card",
            for (i, cm) in m.comments.iter().enumerate() {
                div { class: "comment", key: "{i}",
                    Who { p: cm.author, size: 36 }
                    div { class: "grow", b { class: "nm", "{st.name(&cm.author)}" } span { class: "muted small", " {fmt::ago(cm.time_ms)}" } div { "{cm.text}" } }
                }
            }
            div { class: "row", style: "margin-top:8px",
                input { value: "{text}", placeholder: "Viết bình luận…", maxlength: "500", oninput: move |e| text.set(e.value()) }
                button { class: "primary", disabled: text().trim().is_empty(), onclick: move |_| { if c.act(Body::CommentAdded { match_id: mid.clone(), text: text() }) { text.set(String::new()) } }, "Gửi" }
            }
        }
    }
}
