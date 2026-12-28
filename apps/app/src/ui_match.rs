//! Trang chi tiết trận: xếp đội → thi đấu (bấm điểm / quay) → ELO,
//! rồi video, phân tích, bộ sưu tập ảnh, ghi chú, bình luận. LOCAL_FIRST mục 3, 5, 6, 10, 11.

use crate::analysis::{self, Job};
use crate::card::{Art, Bg};
use crate::fun;
use crate::game::{self, CourtArt, Form, Ic, MatchFlow, ServeCourt, TierBadge, Who};
use crate::ui_feed::{Photo, ReactionBar, ranked};
use crate::{Ctx, Screen, backend, ctx, fmt};
use badminton_core::event::{Body, MatchResult, MediaRef, Mode, PhotoRef};
use badminton_core::identity::AccountId;
use badminton_core::state::{Match, Phase, State, Teams, valid_result};
use dioxus::prelude::*;
use scoring::{Court, Kind, Scoreboard, Setup, Team};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

#[component]
pub fn MatchPage(mid: String) -> Element {
    let c = ctx();
    let st = (c.st)();
    let _ = (c.tick)();
    let Some(me) = backend::identity().map(|i| i.account()) else { return rsx! {} };
    let Some(m) = st.matches.get(&mid).cloned().map(Rc::new) else {
        return rsx! {
            button { class: "back", onclick: move |_| c.go(Screen::Feed), Ic { n: "back" } "Sảnh" }
            p { "Không tìm thấy trận." }
        };
    };
    let is_owner = m.owner == me;
    let cancel = {
        let mid = mid.clone();
        rsx! {
            if is_owner && m.result.is_none() && m.phase != Phase::Cancelled {
                button { class: "danger big cancel", onclick: move |_| { if c.act(Body::MatchCancelled { match_id: mid.clone() }) { c.say("Đã huỷ trận") } }, "Huỷ trận" }
            }
        }
    };
    let talk = rsx! {
        div { Note { m: m.clone() } }
        div { Comments { m: m.clone() } }
    };
    // Đang bấm điểm: bảng điểm chiếm trọn màn, phần còn lại nằm bên dưới.
    if is_owner && m.phase == Phase::Playing && m.mode == Mode::Referee {
        return rsx! {
            ScoreKeeper { m: m.clone() }
            div { class: "k-more", div { class: "talkrow", {talk} } {cancel} }
        };
    }
    if is_owner && m.phase == Phase::NeedTeams {
        return rsx! {
            button { class: "back", onclick: move |_| c.go(Screen::Feed), Ic { n: "back" } "Sảnh" }
            TeamSetup { m: m.clone() }
            div { class: "talkrow", {talk} }
            {cancel}
        };
    }
    let (label, cls) = fmt::phase(&m);
    let mode = if m.mode == Mode::Referee { "Tự bấm điểm" } else { "Quay video" };
    let done = matches!(m.phase, Phase::Settled | Phase::Confirmed);
    let flow = m.result.as_ref().is_some_and(|r| r.rallies.as_ref().is_some_and(|x| !x.is_empty()));
    let can_fix = is_owner && m.result.is_some() && m.phase != Phase::Cancelled && m.can_fix(backend::now_ms());
    let owner = st.name(&m.owner);
    rsx! {
        button { class: "back", onclick: move |_| c.go(Screen::Feed), Ic { n: "back" } "Sảnh" }
        Versus { m: m.clone() }
        div { class: "infobar",
            div { class: "i-what",
                span { class: "pill {cls}", "{label}" }
                span { "{fmt::kind(m.kind)} · {ranked(&m)} · {mode} · {fmt::ago(m.created_ms)}" }
                span { "Chủ trận: {st.display(&m.owner)}" if !m.owner_plays { " (trọng tài)" } }
            }
            ReactionBar { mid: mid.clone(), detail: false }
            if done {
                button { class: "primary", onclick: { let m = m.clone(); move |_| fun::share_match(c, &m) }, Ic { n: "share" } "Khoe trận này" }
            }
        }
        if !done { Steps { phase: m.phase, ranked: m.ranked } }
        div { class: "mgrid", class: if flow { "flow3" },
            div { class: "g-main",
                match m.phase {
                    Phase::NeedTeams => rsx! { Wait { who: m.owner, title: "Đang xếp đội", sub: "{owner} chia đội xong là trận bắt đầu." } },
                    Phase::Ready if is_owner => rsx! {
                        div { class: "card",
                            h3 { "Sẵn sàng" }
                            p { "Đã xếp đội. Khi mọi người vào sân, bấm bắt đầu." }
                            button { class: "primary cta", onclick: { let id = mid.clone(); move |_| { c.act(Body::MatchStarted { match_id: id.clone() }); } }, Ic { n: "play" } "Bắt đầu trận" }
                            button { class: "big", onclick: { let m2 = m.clone(); move |_| reteam(c, &m2) }, Ic { n: "swap" } "Đổi bên giao cầu trước" }
                        }
                    },
                    Phase::Ready => rsx! { Wait { who: m.owner, title: "Sắp vào trận", sub: "{owner} sắp bắt đầu." } },
                    Phase::Playing if is_owner => rsx! {
                        Recorder { m: m.clone() }
                        ResultForm { m: m.clone(), revise: false }
                    },
                    Phase::Playing => rsx! { Wait { who: m.owner, title: "Trận đang diễn ra", sub: "{owner} giữ bảng điểm, kết quả tự về máy bạn." } },
                    Phase::Disputed => rsx! { div { class: "card",
                        for (p, r) in m.disputes.iter() { p { key: "{p}", "{st.name(p)} báo sai: {r}" } }
                        p { class: "muted small", "Chưa tính ELO cho tới khi {owner} sửa tỷ số." }
                    } },
                    Phase::Settled => rsx! { EloTable { m: m.clone() } },
                    Phase::Confirmed => rsx! { div { class: "card small muted", "Trận giao hữu không tính ELO." } },
                    Phase::Cancelled => rsx! { div { class: "card muted", "Trận đã bị huỷ." } },
                }
                Highlights { m: m.clone() }
                if can_fix && !flow { Fix { m: m.clone() } }
            }
            if flow { div { class: "g-flow", MatchFlow { m: m.clone() } if can_fix { Fix { m: m.clone() } } } }
            div { class: "g-talk",
                if m.result.is_some() || m.has_video() || !m.photos.is_empty() { div { Media { m: m.clone() } } }
                {talk}
            }
        }
        {cancel}
    }
}

/// Người xem chờ chủ trận.
#[component]
fn Wait(who: AccountId, title: &'static str, sub: String) -> Element {
    rsx! {
        div { class: "card waitcard",
            Who { p: who, size: 58, frame: "gold" }
            div { class: "grow", b { "{title}" } p { "{sub}" } }
            Art { k: "shuttle" }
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

/// Lông vũ rơi khi ăn mừng.
#[component]
fn Feathers(n: usize) -> Element {
    rsx! {
        div { class: "feathers", "aria-hidden": "true",
            for i in 0..n { i { key: "{i}", style: "left:{(i * 37 + 5) % 98}%;animation-delay:{(i * 53 % 17) as f32 / 10.0}s;--dx:{(i as i32 * 29 % 90) - 45}px;--r:{(i as i32 * 97 % 700) - 350}deg" } }
        }
    }
}

/// Hai đội hai màu đối mặt. Trước trận: phong độ, ai giao, ai nhận. Sau trận: ELO tăng giảm.
#[component]
fn Arena(m: Rc<Match>, a: Vec<AccountId>, b: Vec<AccountId>, #[props(default)] serve: Option<(AccountId, AccountId)>, #[props(default)] onpick: Option<EventHandler<AccountId>>) -> Element {
    let c = ctx();
    let st = (c.st)();
    let rules = rating::Ruleset::v1();
    let me = backend::identity().map(|i| i.account());
    let winner = m.result.as_ref().map(|r| r.winner);
    let games = m.result.as_ref().map(|r| r.games.clone()).unwrap_or_default();
    let sets = (games.iter().filter(|(a, b)| a > b).count(), games.iter().filter(|(a, b)| b > a).count());
    let side = |ids: &[AccountId], team: Team| {
        let k = if team == Team::A { "a" } else { "b" };
        rsx! {
            div { class: "vside {k}", class: if winner.is_some_and(|w| w != team) { "lost" },
                for p in ids.iter().copied() {
                    {
                        // Trận đã tính ELO thì hiện điểm ngay sau trận đó, không phải điểm hôm nay.
                        let now = st.head(&p, m.kind, &rules);
                        let l = m.elo.get(&p);
                        let (r, n) = l.map_or((now.rating, now.games), |l| (l.after, l.games_after));
                        let recent = me.filter(|_| winner.is_none()).map(|me| game::stats(&st, &me, &p, Some(m.kind)).recent).unwrap_or_default();
                        let tag = match serve { Some((x, _)) if x == p => Some(("srv", "Giao cầu")), Some((_, y)) if y == p => Some(("rcv", "Nhận cầu")), _ => None };
                        rsx! {
                            div { key: "{p}", class: "vp", class: if onpick.is_some() { "click" }, onclick: move |_| if let Some(f) = onpick { f.call(p) },
                                Bg { k: backend::banner(&st, &p), clip: true }
                                if let Some((cls, t)) = tag { span { class: "vtag {cls}", if cls == "srv" { Art { k: "shuttle" } } "{t}" } }
                                Who { p, size: if ids.len() > 1 { 38 } else { 52 }, frame: "white" }
                                b { "{st.name(&p)}" }
                                span { class: "small", span { class: "vt", "{fmt::tier(r, n)} · " } "{r}" }
                                if let Some(l) = l { span { class: if l.delta >= 0 { "vdelta up" } else { "vdelta" }, if l.delta >= 0 { "+{l.delta}" } else { "−{-l.delta}" } } }
                                if !recent.is_empty() { Form { recent } }
                            }
                        }
                    }
                }
            }
        }
    };
    rsx! {
        div { class: if a.len() > 1 { "arena duo" } else { "arena" },
            {side(&a, Team::A)}
            div { class: "vmid",
                if games.is_empty() { span { class: "vsword", "VS" } }
                else { div { class: "sets", "{sets.0}" i { ":" } "{sets.1}" } }
            }
            {side(&b, Team::B)}
            i { class: "flash", "aria-hidden": "true" }
        }
    }
}

/// Cơ hội thắng theo ELO và thành tích từng gặp nhau.
#[component]
fn Odds(m: Rc<Match>, a: Vec<AccountId>, b: Vec<AccountId>) -> Element {
    let st = (ctx().st)();
    let o = chance(&st, &m, &a, &b);
    let past = match (&a[..], &b[..], backend::identity().map(|i| i.account())) {
        ([a], [b], Some(me)) => Some(fun::duel(&st.feed(&me), a, b).score()).filter(|x| x.0 + x.1 > 0),
        _ => None,
    };
    rsx! {
        div { class: "odds",
            span { "{o}%" }
            div { class: "oddsbar", i { style: "width:{o}%" } }
            span { "{100 - o}%" }
            small { "Cơ hội thắng theo ELO" if let Some((w, l)) = past { ". Đã gặp nhau {w + l} trận: {st.name(&a[0])} thắng {w}, {st.name(&b[0])} thắng {l}" } }
        }
    }
}

/// Cơ hội thắng của đội A (%) nếu chia đội như vậy.
fn chance(st: &State, m: &Match, a: &[AccountId], b: &[AccountId]) -> i32 {
    let teams = Teams { a: a.to_vec(), b: b.to_vec(), first_server: Team::A, server_player: 0, receiver_player: 0 };
    game::odds(st, &Match { teams: Some(teams), ..m.clone() }).unwrap_or(50)
}

/// Màn đối đầu: hai đội hai màu, tỷ số ở giữa.
#[component]
fn Versus(m: Rc<Match>) -> Element {
    let c = ctx();
    let st = (c.st)();
    let rules = rating::Ruleset::v1();
    let verdict = backend::identity().and_then(|i| game::won(&m, &i.account()));
    let Some(t) = m.teams.clone() else {
        // Chưa xếp đội: các ghế.
        let players = m.players();
        let n = players.len();
        return rsx! {
            div { class: "seats room", style: "--n:{n}",
                CourtArt {}
                for p in players {
                    {
                        let h = st.head(&p, m.kind, &rules);
                        rsx! {
                            div { key: "{p}", class: "seat on",
                                Bg { k: backend::banner(&st, &p), clip: true }
                                Who { p, size: 42, frame: "gold" }
                                b { "{st.name(&p)}" }
                                span { class: "muted", "{h.rating}" }
                            }
                        }
                    }
                }
            }
        };
    };
    let games = m.result.as_ref().map(|r| r.games.clone()).unwrap_or_default();
    // Người ngoài trận xem thì ghi tên đội thắng.
    let won = m.result.as_ref().filter(|_| verdict.is_none() && m.phase != Phase::Cancelled).map(|r| (r.winner, fmt::names(&st, if r.winner == Team::A { &t.a } else { &t.b })));
    rsx! {
        section { class: if m.result.is_none() { "versus intro" } else { "versus" },
            if verdict == Some(true) { Feathers { n: 14 } }
            if let Some(v) = verdict { div { class: if v { "banner win" } else { "banner loss" }, if v { "Chiến thắng" } else { "Thất bại" } } }
            if let Some((w, name)) = won { div { class: if w == Team::A { "banner ta" } else { "banner tb" }, "{name} thắng" } }
            Arena { m: m.clone(), a: t.a.clone(), b: t.b.clone() }
            if !games.is_empty() {
                div { class: "setline", for (i, (a, b)) in games.iter().enumerate() { span { key: "{i}", class: if a > b { "wa" } else { "wb" }, small { "Ván {i + 1}" } b { "{a}" } "-" b { "{b}" } } } }
            } else if m.ranked && m.phase != Phase::Cancelled {
                Odds { m: m.clone(), a: t.a.clone(), b: t.b.clone() }
            }
        }
    }
}

/// Trận đang ở bước nào.
#[component]
fn Steps(phase: Phase, ranked: bool) -> Element {
    let at = match phase {
        Phase::NeedTeams => 0,
        Phase::Ready | Phase::Playing => 1,
        Phase::Disputed => 2,
        Phase::Settled | Phase::Confirmed => 3,
        Phase::Cancelled => return rsx! {},
    };
    rsx! {
        div { class: "steps",
            for (i, t) in ["Xếp đội", "Thi đấu", if ranked { "Tính ELO" } else { "Hoàn tất" }].into_iter().enumerate() {
                span { key: "{i}", class: if i < at { "done" } else if i == at { "now" } else { "" }, "{t}" }
            }
        }
    }
}

/// Phòng chờ: hai đội đứng đối mặt, đổi cách chia hay người giao là sân khấu đổi theo ngay.
#[component]
fn TeamSetup(m: Rc<Match>) -> Element {
    let c = ctx();
    let st = (c.st)();
    let players = m.players();
    let mut pairing = use_signal(|| 0usize);
    let mut first = use_signal(|| Team::A);
    let mut server = use_signal(|| 0u8);
    let mut receiver = use_signal(|| 0u8);
    let mut tossing = use_signal(|| false);
    let doubles = m.kind == Kind::Doubles;
    let pairings: Vec<(Vec<AccountId>, Vec<AccountId>)> = if !doubles {
        vec![(vec![players[0]], vec![players[1]])]
    } else {
        let p = &players;
        vec![
            (vec![p[0], p[1]], vec![p[2], p[3]]),
            (vec![p[0], p[2]], vec![p[1], p[3]]),
            (vec![p[0], p[3]], vec![p[1], p[2]]),
        ]
    };
    let at = pairing().min(pairings.len() - 1);
    let (ta, tb) = pairings[at].clone();
    let (serving, receiving) = if first() == Team::A { (ta.clone(), tb.clone()) } else { (tb.clone(), ta.clone()) };
    let of = |v: &[AccountId], i: u8| v[(i as usize).min(v.len() - 1)];
    let serve = (of(&serving, server()), of(&receiving, receiver()));
    let odds: Vec<i32> = pairings.iter().map(|(a, b)| chance(&st, &m, a, b)).collect();
    // Chỉ gắn nhãn khi đúng một cách chia cân hơn hẳn các cách còn lại.
    let gap = odds.iter().map(|o| (o - 50).abs()).min().unwrap_or(0);
    let even = Some(odds.iter().filter(|o| (*o - 50).abs() == gap).count()).filter(|n| *n == 1 && doubles).and_then(|_| odds.iter().position(|o| (o - 50).abs() == gap));
    let mid = m.id.clone();
    let mode = if m.mode == Mode::Referee { "Tự bấm điểm" } else { "Quay video" };
    let (pa, pb) = (ta.clone(), tb.clone());
    let pick = move |p: AccountId| {
        for (team, v) in [(Team::A, &pa), (Team::B, &pb)] {
            if let Some(i) = v.iter().position(|x| *x == p) {
                first.set(team);
                server.set(i as u8);
            }
        }
    };
    rsx! {
        section { class: "versus intro prematch",
            div { class: "pm-top",
                b { "Phòng chờ" }
                span { "Đánh {fmt::kind(m.kind).to_lowercase()}" }
                span { "{ranked(&m)}" }
                span { "{mode}" }
                if !m.owner_plays { span { "Bạn làm trọng tài" } }
            }
            // Khoá theo cách chia: đổi đội là hai bên lao vào lại.
            for k in [at] { div { key: "{k}", Arena { m: m.clone(), a: ta.clone(), b: tb.clone(), serve, onpick: pick.clone() } } }
            Odds { m: m.clone(), a: ta.clone(), b: tb.clone() }
        }
        div { class: "deck", class: if doubles { "duo" },
            if doubles {
                div { class: "card",
                    h3 { "Chia đội" }
                    for (i, (a, b)) in pairings.iter().enumerate() {
                        button { key: "{i}", class: if at == i { "split on" } else { "split" }, "aria-pressed": at == i, onclick: move |_| pairing.set(i),
                            span { class: "sa", for p in a.iter() { span { key: "{p}", "{st.name(p)}" } } }
                            span { class: "so", b { "{odds[i]}–{100 - odds[i]}" } if even == Some(i) { small { "Cân nhất" } } }
                            span { class: "sb", for p in b.iter() { span { key: "{p}", "{st.name(p)}" } } }
                        }
                    }
                }
            }
            div { class: "card",
                div { class: "row spread",
                    h3 { "Giao cầu trước" }
                    button { class: "toss", class: if tossing() { "on" }, disabled: tossing(), onclick: move |_| async move {
                        tossing.set(true);
                        let a = document::eval("return Math.random() < .5").await.is_ok_and(|v| v.as_bool() == Some(true));
                        if !crate::STILL() { crate::sleep(Duration::from_millis(650)).await; }
                        first.set(if a { Team::A } else { Team::B });
                        tossing.set(false);
                        fun::play("hit");
                    }, Art { k: "shuttle" } "Tung cầu" }
                }
                div { class: "seg teams",
                    button { class: if first() == Team::A { "on" }, "aria-pressed": first() == Team::A, onclick: move |_| first.set(Team::A), "{fmt::names(&st, &ta)}" }
                    button { class: if first() == Team::B { "on" }, "aria-pressed": first() == Team::B, onclick: move |_| first.set(Team::B), "{fmt::names(&st, &tb)}" }
                }
                if doubles {
                    div { class: "whos",
                        div {
                            label { "Người giao đầu tiên" }
                            div { class: "seg",
                                for (i, p) in serving.iter().enumerate() {
                                    button { key: "{p}", class: if server() as usize == i { "on" }, onclick: move |_| server.set(i as u8), "{st.name(p)}" }
                                }
                            }
                        }
                        div {
                            label { "Người nhận đầu tiên" }
                            div { class: "seg",
                                for (i, p) in receiving.iter().enumerate() {
                                    button { key: "{p}", class: if receiver() as usize == i { "on" }, onclick: move |_| receiver.set(i as u8), "{st.name(p)}" }
                                }
                            }
                        }
                    }
                } else {
                    p { class: "muted small", "Chạm vào ảnh người chơi ở trên cũng chọn được." }
                }
            }
            div { class: "go-box",
                button {
                    class: "primary cta",
                    onclick: move |_| {
                        let ok = c.act(Body::TeamsSet {
                            match_id: mid.clone(),
                            team_a: ta.clone(),
                            team_b: tb.clone(),
                            first_server: first(),
                            server_player: if doubles { server() } else { 0 },
                            receiver_player: if doubles { receiver() } else { 0 },
                        });
                        if ok { c.act(Body::MatchStarted { match_id: mid.clone() }); }
                    },
                    Ic { n: "play" } "Bắt đầu trận"
                }
                p { "{st.name(&serve.0)} giao cho {st.name(&serve.1)} từ ô phải" }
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

/// Lúc đáng chú ý nhất ngay sau pha cầu vừa rồi. `None` trong điểm quyết định = cả hai đội.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Moment {
    Start,
    Won(Team),
    Game(Team),
    Ends,
    Rest(Team),
    MatchPoint(Option<Team>),
    GamePoint(Option<Team>),
    Run(Team, usize),
    Serve,
}

/// Các pha của ván đang đánh (vừa hết ván thì là ván vừa xong).
fn this_game<'a>(b: &'a Scoreboard, s: &scoring::State) -> &'a [Team] {
    let mut done = &s.finished_games[..];
    if s.score == (0, 0) || s.winner.is_some() {
        done = &done[..done.len().saturating_sub(1)];
    }
    let n: usize = done.iter().map(|(a, b)| *a as usize + *b as usize).sum();
    &b.rallies[n.min(b.rallies.len())..]
}

fn moment(b: &Scoreboard) -> Moment {
    let s = b.state();
    if let Some(w) = s.winner {
        return Moment::Won(w);
    }
    let Some(&last) = b.rallies.last() else { return Moment::Start };
    if s.score == (0, 0) {
        return Moment::Game(last);
    }
    if s.change_ends {
        return Moment::Ends;
    }
    // Thử cộng một điểm cho từng bên: ván hay trận có kết thúc không.
    let end = |t: Team| {
        let n = b.clone().point(t).ok()?;
        (n.finished_games.len() > s.finished_games.len()).then_some(n.winner.is_some())
    };
    match (end(Team::A), end(Team::B)) {
        (Some(true), Some(true)) => return Moment::MatchPoint(None),
        (Some(true), _) => return Moment::MatchPoint(Some(Team::A)),
        (_, Some(true)) => return Moment::MatchPoint(Some(Team::B)),
        (Some(_), Some(_)) => return Moment::GamePoint(None),
        (Some(_), _) => return Moment::GamePoint(Some(Team::A)),
        (_, Some(_)) => return Moment::GamePoint(Some(Team::B)),
        _ => {}
    }
    let (mine, other) = if last == Team::A { s.score } else { (s.score.1, s.score.0) };
    let half = half(b);
    if mine == half && other < half {
        return Moment::Rest(last);
    }
    let run = this_game(b, &s).iter().rev().take_while(|w| **w == last).count();
    if run >= 3 { Moment::Run(last, run) } else { Moment::Serve }
}

/// Điểm nghỉ giữa ván: 11 khi chơi tới 21.
fn half(b: &Scoreboard) -> u8 {
    b.setup.format.points_to_win / 2 + 1
}

/// Phím tắt: bấm hộ đúng nút trên màn nên không có đường ghi điểm thứ hai. Bỏ qua khi đang gõ chữ.
/// Kèm giữ màn hình sáng khi đang có bảng điểm (máy đặt trên ghế, giữa hai pha không ai chạm).
const KEYS: &str = r#"
if (!window.bmKeys) {
  window.bmKeys = 1;
  addEventListener("keydown", (e) => {
    const k = document.querySelector(".keeper"), z = e.code === "KeyZ";
    if (!k || e.repeat || e.altKey || ((e.ctrlKey || e.metaKey) && !z) || document.querySelector(".modal-bg, .levelup")) return;
    if (e.target.closest?.("input, textarea, select, [contenteditable]")) return;
    const n = e.key === "ArrowLeft" ? "left" : e.key === "ArrowRight" ? "right" : z ? "undo" : e.code === "KeyX" ? "flip" : 0;
    if (n) { e.preventDefault(); k.querySelector(`[data-key=${n}]`)?.click(); }
  });
}
clearInterval(window.bmWake);
const wake = async () => {
  if (!document.querySelector(".keeper:not(.over)")) { clearInterval(window.bmWake); window.bmLock?.release(); window.bmLock = null; return; }
  if ((!window.bmLock || window.bmLock.released) && document.visibilityState === "visible") try { window.bmLock = await navigator.wakeLock?.request("screen"); } catch {}
};
window.bmWake = setInterval(wake, 4000); wake();
"#;

/// Bảng bấm điểm cho trọng tài (luật BWF trong crate `scoring`). Bản nháp lưu sau mỗi điểm.
#[component]
fn ScoreKeeper(m: Rc<Match>) -> Element {
    let c = ctx();
    let st = (c.st)();
    let mm = m.clone();
    let mut board = use_signal(move || load_board(&mm));
    // Vừa cộng điểm (không phải hoàn tác hay mở lại app) thì mới diễn hiệu ứng.
    let mut hit = use_signal(|| false);
    let flip_key = format!("flip:{}", m.id);
    let fk = flip_key.clone();
    // Đổi trái/phải trên bảng cho khớp với sân ngoài đời.
    let mut flip = use_signal(move || backend::store().kv_get(&fk).ok().flatten().as_deref() == Some("1"));
    use_effect(|| { document::eval(KEYS); });
    let Some(b) = board() else { return rsx! { div { class: "card", "Chưa xếp đội." } } };
    let s = b.state();
    let t = m.teams.clone().unwrap();
    let team = |x: Team| fmt::names(&st, if x == Team::A { &t.a } else { &t.b });
    let name_of = |x: Team, idx: u8| -> String {
        let v = if x == Team::A { &t.a } else { &t.b };
        v.get(idx as usize).map(|p| st.name(p)).unwrap_or_default()
    };
    let server = name_of(s.server, s.server_player);
    let receiver = name_of(s.server.other(), s.receiver_player);
    let court = if s.serve_court == Court::Right { "ô phải" } else { "ô trái" };
    let doubles = m.kind == Kind::Doubles;
    let (ga, gb) = s.games_won();
    let n = b.rallies.len();
    let last = b.rallies.last().copied().filter(|_| hit());
    let now = moment(&b);
    let either = |x: Option<Team>| x.map_or("Cả hai đội".to_string(), team);
    let (cls, title, sub) = match now {
        Moment::Start => ("start", "Ván 1".to_string(), format!("{server} giao cầu trước, từ ô phải")),
        Moment::Won(w) => ("won", "Hết trận".into(), format!("{} thắng {}-{}", team(w), ga.max(gb), ga.min(gb))),
        Moment::Game(w) => {
            let (x, y) = *s.finished_games.last().unwrap();
            ("over", format!("Hết ván {}", s.finished_games.len()), format!("{} thắng {}-{}, đổi sân", team(w), x.max(y), x.min(y)))
        }
        Moment::Ends => ("over", "Đổi sân".into(), format!("Ván quyết định, đã có đội chạm {}", half(&b))),
        Moment::Rest(w) => ("rest", "Nghỉ giữa ván".into(), format!("{} chạm {} trước", team(w), half(&b))),
        Moment::MatchPoint(w) => ("hot mp", "Điểm quyết định trận".into(), either(w)),
        Moment::GamePoint(w) => ("hot", "Điểm quyết định ván".into(), either(w)),
        Moment::Run(w, k) => ("run", format!("{k} điểm liền"), team(w)),
        Moment::Serve => ("serve", format!("{server} giao cầu"), if doubles { format!("Từ {court} cho {receiver}") } else { format!("Từ {court}") }),
    };
    // Màn chớp chỉ hiện khi khoảnh khắc vừa đổi, không lặp lại ở từng điểm quyết định.
    let splash = match now {
        Moment::Start => true,
        Moment::Serve | Moment::Run(..) | Moment::Won(_) => false,
        _ => hit() && { let mut p = b.clone(); p.undo(); moment(&p) != now },
    };
    let ends = matches!(now, Moment::Game(_) | Moment::Ends);
    let chance = |x: Team| matches!(now, Moment::MatchPoint(w) | Moment::GamePoint(w) if w.is_none_or(|w| w == x));
    // Tỷ số luôn đọc theo đúng thứ tự trái, phải đang thấy trên bảng.
    let lr = |a: u8, b: u8| if flip() { (b, a) } else { (a, b) };
    let (lc, rc) = if flip() { ("b", "a") } else { ("a", "b") };
    let sets = lr(ga, gb);
    let tape: Vec<(Team, u8)> = {
        let (mut x, mut y) = (0, 0);
        this_game(&b, &s).iter().map(|w| (*w, if *w == Team::A { x += 1; x } else { y += 1; y })).collect()
    };
    let tape_no = if s.score == (0, 0) || s.winner.is_some() { s.finished_games.len().max(1) } else { s.game_number() };
    // Mỗi hàng 12 pha, giữ hai hàng cuối; chỗ thấp chỉ hiện hàng đang ghi.
    let line = tape.len().saturating_sub(1) / 12;
    let from = line.saturating_sub(1) * 12;
    let foot = |x: Team| {
        if s.server == x { if doubles { format!("{server} giao, {court}") } else { format!("Giao cầu, {court}") } }
        else if doubles { format!("{receiver} nhận") }
        else { "Chạm +1".into() }
    };
    let names = [team(Team::A), team(Team::B)].map(|n| n.replace(" & ", " và "));
    let mid = m.id.clone();
    let point = move |team: Team| {
        let mut bb = board().unwrap();
        let old = bb.state();
        if let Ok(s) = bb.point(team) {
            save_board(&mid, &bb);
            board.set(Some(bb));
            hit.set(true);
            fun::play(if s.winner.is_some() { "win" } else if s.finished_games.len() > old.finished_games.len() { "game" } else { "hit" });
            fun::say(&fun::call(&old, &s, &names[usize::from(team == Team::B)]));
        }
    };
    let (mid2, mid3) = (m.id.clone(), m.id.clone());
    let half_btn = |x: Team, ids: &[AccountId], k: &'static str, pts: u8, key: &'static str, mut go: Box<dyn FnMut(Team)>| {
        let serving = s.server == x && s.winner.is_none();
        rsx! {
            button { class: "{k}", class: if serving { "serving" }, class: if chance(x) { "chance" }, disabled: s.winner.is_some(), "data-key": key,
                "aria-label": "Cộng điểm cho {team(x)}, đang có {pts}", onclick: move |_| go(x),
                span { class: "kbg", "aria-hidden": "true", for p in ids.iter() { span { key: "{p}", Bg { k: backend::banner(&st, p) } } } }
                span { class: "nm", if ids.len() > 1 { for p in ids.iter() { span { key: "{p}", "{st.name(p)}" } } } else { "{team(x)}" } }
                // Khoá theo số pha: mỗi điểm là một nhịp nảy mới, kể cả khi một đội ghi liền.
                for i in [if last == Some(x) { n } else { 0 }] {
                    span { key: "{i}", class: if i > 0 { "pts pop" } else { "pts" }, "{pts}" if i > 0 { Art { k: "shuttle", class: "burst" } i { class: "ring", "aria-hidden": "true" } } }
                }
                span { class: "small", {foot(x)} }
            }
        }
    };
    let (ka, kb) = if flip() { ("right", "left") } else { ("left", "right") };
    rsx! {
        div { class: "keeper", class: if s.winner.is_some() { "over" },
            div { class: "k-top",
                button { class: "k-ib", "aria-label": "Về sảnh, điểm đã lưu", title: "Về sảnh, điểm đã lưu", onclick: move |_| c.go(Screen::Feed), Ic { n: "back" } }
                b { class: "kt", if s.winner.is_some() { "Hết trận" } else { "Ván {s.game_number()}" } }
                div { class: "games", for (i, (x, y)) in s.finished_games.iter().enumerate() { { let g = lr(*x, *y); rsx! { span { key: "{i}", "{g.0}-{g.1}" } } } } }
                div { class: "k-sets", "aria-label": "Số ván thắng {sets.0} {sets.1}", b { class: lc, "{sets.0}" } b { class: rc, "{sets.1}" } }
                button { class: "k-ib", "aria-label": "Ghi chú, bình luận, huỷ trận", title: "Ghi chú, bình luận, huỷ trận", onclick: move |_| { document::eval("document.querySelector('.k-more')?.scrollIntoView({behavior: document.querySelector('.app.still') ? 'auto' : 'smooth'})"); }, Ic { n: "note" } }
            }
            div { class: "k-now {cls}", role: "status", if cls == "run" { Ic { n: "fire" } } b { "{title}" } span { "{sub}" } }
            div { class: "k-field",
                div { class: "board", class: if flip() { "flip" },
                    {half_btn(Team::A, &t.a, "a", s.score.0, ka, Box::new(point.clone()))}
                    {half_btn(Team::B, &t.b, "b", s.score.1, kb, Box::new(point))}
                }
                for i in [n] { if splash { div { key: "{i}", class: "k-splash {cls}", "aria-hidden": "true", b { "{title}" } span { "{sub}" } } } }
                if let Some(w) = s.winner {
                    div { class: if w == Team::A { "k-final a" } else { "k-final b" },
                        div { class: "kbg", "aria-hidden": "true", for p in if w == Team::A { t.a.iter() } else { t.b.iter() } { span { key: "{p}", Bg { k: backend::banner(&st, p) } } } }
                        Feathers { n: 14 }
                        span { class: "kf-word", "Thắng trận" }
                        b { class: "kf-name", "{team(w)}" }
                        // Đọc theo đội thắng: điểm của họ đứng trước.
                        div { class: "kf-games", for (i, (x, y)) in s.finished_games.iter().enumerate() { span { key: "{i}", if w == Team::A { "{x}-{y}" } else { "{y}-{x}" } } } }
                        button { class: "primary cta", onclick: move |_| {
                            let bb = board().unwrap();
                            let s = bb.state();
                            let result = MatchResult { games: s.finished_games.clone(), winner: w, rallies: Some(bb.rallies.clone()) };
                            if c.act(Body::MatchFinished { match_id: mid3.clone(), result }) {
                                for k in ["score", "flip"] { let _ = backend::store().kv_del(&format!("{k}:{mid3}")); }
                                c.say("Đã lưu, kết quả tự gửi tới mọi người");
                            }
                        }, Ic { n: "check" } "Lưu kết quả" }
                    }
                }
            }
            div { class: "k-side",
                if let Some(winner) = s.winner {
                    Highlights { m: Rc::new(Match { result: Some(MatchResult { games: s.finished_games.clone(), winner, rallies: Some(b.rallies.clone()) }), ..(*m).clone() }) }
                } else {
                    CourtView { a: t.a.clone(), b: t.b.clone(), s: s.clone(), flip: flip() }
                }
                div { class: "k-tape",
                    h3 { "Chuỗi điểm ván {tape_no}" }
                    for l in 0..2usize {
                        div { key: "{l}", class: if from + l * 12 == line * 12 { "tape" } else { "tape alt" },
                            for x in (0..12).map(|i| tape.get(from + l * 12 + i)) { span { class: match x { Some((Team::A, _)) => "a", Some(_) => "b", None => "" }, if let Some((_, p)) = x { "{p}" } } }
                        }
                    }
                }
                div { class: "k-games",
                    for i in 0..m.format.max_games() as usize {
                        {
                            let g = s.finished_games.get(i).copied();
                            let live = g.is_none() && i == s.finished_games.len() && s.winner.is_none();
                            let v = g.or(live.then_some(s.score)).map(|(x, y)| lr(x, y));
                            let k = match g { Some((x, y)) if x > y => "a", Some(_) => "b", None if live => "live", None => "" };
                            rsx! { div { key: "{i}", class: k, small { "Ván {i + 1}" } b { if let Some((x, y)) = v { "{x}-{y}" } else { "–" } } } }
                        }
                    }
                }
            }
            div { class: "k-bar",
                button { class: "k-undo", "data-key": "undo", disabled: b.rallies.is_empty(), onclick: move |_| {
                    let mut bb = board().unwrap();
                    bb.undo();
                    hit.set(false);
                    fun::play("undo");
                    save_board(&mid2, &bb);
                    board.set(Some(bb));
                }, Ic { n: "undo" } span { "Hoàn tác" } }
                button { class: "k-flip", class: if ends { "hot" }, "data-key": "flip", "aria-pressed": flip(), title: "Đổi trái phải trên bảng cho khớp với sân", onclick: move |_| {
                    flip.toggle();
                    let _ = backend::store().kv_set(&flip_key, if flip() { "1" } else { "0" });
                }, Ic { n: "swap" } span { "Đổi bên" } }
                fun::SoundToggles {}
                p { class: "k-keys", kbd { "←" } kbd { "→" } "cộng điểm" kbd { "Z" } "hoàn tác" kbd { "X" } "đổi bên" }
            }
        }
    }
}

/// Sân nhìn từ trên kèm tên từng người đúng ô đang đứng.
#[component]
fn CourtView(a: Vec<AccountId>, b: Vec<AccountId>, s: scoring::State, flip: bool) -> Element {
    let st = (ctx().st)();
    let name = |x: Team, i: u8| if x == Team::A { a.get(i as usize) } else { b.get(i as usize) }.map(|p| st.name(p)).unwrap_or_default();
    let mut spots = vec![];
    for x in [Team::A, Team::B] {
        for slot in [Court::Right, Court::Left] {
            let here = slot == s.serve_court;
            if a.len() < 2 && !here { continue; }
            let right = s.right[usize::from(x == Team::B)];
            let i = if a.len() < 2 { 0 } else if slot == Court::Right { right } else { 1 - right };
            // Quay mặt vào lưới: ô phải của A ở dưới, của B ở trên. Đổi bên là xoay cả sân nửa vòng.
            let (left, low) = ((x == Team::A) != flip, ((slot == Court::Right) == (x == Team::A)) != flip);
            let role = match (here, x == s.server) { (true, true) => "srv", (true, false) => "rcv", _ => "" };
            spots.push((format!("{} {} {role}", if left { "cl" } else { "cr" }, if low { "cb" } else { "ct" }), name(x, i)));
        }
    }
    rsx! {
        div { class: "k-court", class: if flip { "flip" },
            ServeCourt { server: s.server, court: s.serve_court, from: name(s.server, s.server_player), to: name(s.server.other(), s.receiver_player) }
            for (i, (cls, n)) in spots.into_iter().enumerate() { span { key: "{i}", class: "{cls}", "{n}" } }
        }
    }
}

/// Điều đáng nhớ của trận, chỉ tính từ danh sách pha đã bấm.
#[derive(Debug, Default, PartialEq)]
struct Story {
    /// (đội, số điểm liền, ván)
    run: Option<(Team, usize, usize)>,
    /// (đội, ván, điểm mình, điểm đối thủ) lúc bị dẫn xa nhất mà vẫn thắng ván.
    comeback: Option<(Team, usize, u8, u8)>,
    /// (đội, ván, số lần đối thủ chỉ còn một điểm mà vẫn gỡ được rồi thắng ván)
    saved: Option<(Team, usize, usize)>,
    /// Pha đội mình giao cầu: (thắng, tổng), theo thứ tự A, B.
    serve: [(u32, u32); 2],
}

fn story(f: &scoring::Format, first: Team, games: &[(u8, u8)], rallies: &[Team]) -> Option<Story> {
    if rallies.is_empty() || games.iter().map(|(a, b)| *a as usize + *b as usize).sum::<usize>() != rallies.len() {
        return None;
    }
    let mut out = Story::default();
    let (mut server, mut at) = (first, 0);
    for (g, &(ga, gb)) in games.iter().enumerate() {
        let w = if ga > gb { Team::A } else { Team::B };
        let (mut me, mut foe, mut run, mut last, mut saved) = (0u8, 0u8, 0, None, 0);
        for &r in &rallies[at..at + ga as usize + gb as usize] {
            let sv = &mut out.serve[usize::from(server == Team::B)];
            sv.1 += 1;
            sv.0 += u32::from(server == r);
            server = r;
            run = if last == Some(r) { run + 1 } else { 1 };
            last = Some(r);
            if out.run.is_none_or(|x| run > x.1) { out.run = Some((r, run, g + 1)); }
            if r == w {
                saved += usize::from(foe + 1 >= f.cap || (foe + 1 >= f.points_to_win && foe > me));
                me += 1;
            } else {
                foe += 1;
            }
            if foe >= me + 4 && out.comeback.is_none_or(|x| foe - me > x.3 - x.2) { out.comeback = Some((w, g + 1, me, foe)); }
        }
        if saved > 0 && out.saved.is_none_or(|x| saved > x.2) { out.saved = Some((w, g + 1, saved)); }
        at += ga as usize + gb as usize;
    }
    out.run = out.run.filter(|x| x.1 >= 3);
    Some(out)
}

#[component]
fn Highlights(m: Rc<Match>) -> Element {
    let st = (ctx().st)();
    let (Some(t), Some(r)) = (&m.teams, &m.result) else { return rsx! {} };
    let Some(s) = r.rallies.as_ref().and_then(|x| story(&m.format, t.first_server, &r.games, x)) else { return rsx! {} };
    let team = |x: Team| fmt::names(&st, if x == Team::A { &t.a } else { &t.b });
    let mut list: Vec<(&'static str, &'static str, String)> = vec![];
    if let Some((x, g, me, foe)) = s.comeback { list.push(("swap", "Lội ngược dòng", format!("{} bị dẫn {me}-{foe} mà vẫn thắng ván {g}", team(x)))); }
    if let Some((x, g, n)) = s.saved { list.push(("shield", "Thoát hiểm", format!("{} gỡ {n} điểm quyết định rồi thắng ván {g}", team(x)))); }
    if let Some((x, n, g)) = s.run { list.push(("fire", "Chuỗi điểm dài nhất", format!("{} ghi {n} điểm liền ở ván {g}", team(x)))); }
    if let Some((i, g)) = r.games.iter().enumerate().filter(|(_, g)| g.0.max(g.1) > m.format.points_to_win).max_by_key(|(_, g)| g.0 + g.1) { list.push(("star", "Ván căng nhất", format!("Ván {} kéo tới {}-{}", i + 1, g.0, g.1))); }
    let pct = |(w, n): (u32, u32)| if n == 0 { None } else { Some((w * 100 + n / 2) / n) };
    rsx! {
        div { class: "card story",
            h3 { "Khoảnh khắc trận đấu" }
            for (ic, title, text) in list { div { key: "{title}", class: "st", span { class: "sti", Ic { n: ic } } div { b { "{title}" } span { "{text}" } } } }
            div { class: "st-serve",
                b { "Thắng pha khi giao cầu" }
                for (x, k) in [(Team::A, "a"), (Team::B, "b")] {
                    {
                        let v = s.serve[usize::from(x == Team::B)];
                        rsx! {
                            div { key: "{k}", class: k,
                                span { "{team(x)}" }
                                if let Some(p) = pct(v) { i { em { style: "width:{p}%" } } b { "{p}%" } small { "{v.0}/{v.1}" } }
                                else { small { "Không đủ dữ liệu" } }
                            }
                        }
                    }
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
    let (na, nb) = (fmt::names(&st, &t.a), fmt::names(&st, &t.b));
    rsx! {
        div { class: "card scoreform",
            h3 { if revise { "Sửa kết quả" } else { "Nhập tỷ số sau khi quay xong" } }
            div { class: "sf-row sf-head", span {} b { class: "a", "{na}" } b { class: "b", "{nb}" } }
            for i in 0..3usize {
                div { class: "sf-row", key: "{i}",
                    span { "Ván {i + 1}" }
                    input { r#type: "number", inputmode: "numeric", "aria-label": "Ván {i + 1}, điểm của {na}", value: "{g()[i].0}", oninput: move |e| { let mut v = g(); v[i].0 = e.value(); g.set(v) } }
                    input { r#type: "number", inputmode: "numeric", "aria-label": "Ván {i + 1}, điểm của {nb}", value: "{g()[i].1}", oninput: move |e| { let mut v = g(); v[i].1 = e.value(); g.set(v) } }
                }
            }
            if ok { p { class: "sf-win", if winner == Team::A { "{na}" } else { "{nb}" } " thắng {wa.max(wb)}-{wa.min(wb)}" } }
            else if !games.is_empty() {
                p { class: "small", style: "color:var(--warn)", "Tỷ số chưa đúng luật (ván tới 21, hơn 2 điểm, tối đa 30; thắng 2/3 ván)." }
            }
            button { class: "primary big", disabled: !ok, onclick: move |_| {
                let body = if revise {
                    Body::ResultRevised { match_id: mid.clone(), rev, result: result.clone() }
                } else {
                    Body::MatchFinished { match_id: mid.clone(), result: result.clone() }
                };
                if c.act(body) { c.say("Đã lưu, kết quả tự gửi tới mọi người") }
            }, if revise { "Lưu tỷ số mới" } else { "Lưu kết quả" } }
        }
    }
}

/// Chủ trận bấm nhầm: sửa tỷ số hoặc xoá trận trong 24 giờ.
#[component]
fn Fix(m: Rc<Match>) -> Element {
    let c = ctx();
    let mut open = use_signal(|| false);
    let mut ask = use_signal(|| false);
    let mid = m.id.clone();
    rsx! {
        div { class: "card",
            p { class: "muted small", "Bạn lưu trận này nên bạn sửa được trong 24 giờ. ELO của mọi người tự tính lại." }
            div { class: "row",
                button { class: "grow", onclick: move |_| { ask.set(false); open.set(!open()) }, if open() { "Đóng" } else { "Sửa tỷ số" } }
                button { class: "danger grow", onclick: move |_| {
                    if !ask() { return ask.set(true); }
                    if c.act(Body::MatchCancelled { match_id: mid.clone() }) { c.say("Đã xoá trận, ELO trả về như cũ") }
                }, if ask() { "Bấm lần nữa để xoá" } else { "Xoá trận" } }
            }
        }
        if open() { ResultForm { m: m.clone(), revise: true } }
    }
}

#[component]
fn EloTable(m: Rc<Match>) -> Element {
    let c = ctx();
    let st = (c.st)();
    // Đội thắng đứng trước, cùng thứ tự với màn đối đầu.
    let mut rows: Vec<_> = m.elo.iter().collect();
    rows.sort_by_key(|(p, _)| (game::won(&m, p) != Some(true), m.teams.as_ref().and_then(|t| t.a.iter().chain(&t.b).position(|x| x == *p))));
    rsx! {
        div { class: "card",
            h3 { "Thay đổi ELO ({fmt::kind(m.kind)})" }
            for (p, l) in rows {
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
                            TierBadge { ix, size: 60 }
                            div { class: "elonum", b { class: "num", "data-n": "{l.after}", "{l.after}" } span { class: if l.delta >= 0 { "elo-up" } else { "elo-down" }, if l.delta >= 0 { "+{l.delta}" } else { "−{-l.delta}" } } }
                        }
                    }
                }
            }
            p { class: "muted small", "ELO tính theo thứ tự giờ lưu trận. Máy nào cũng tự tính lại được từ các trận đã có." }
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

#[cfg(test)]
mod tests {
    use super::*;
    use Team::{A, B};

    fn board(seq: &[(Team, usize)]) -> Scoreboard {
        let mut b = Scoreboard::new(Setup::singles(A)).unwrap();
        for &(t, n) in seq { for _ in 0..n { b.point(t).unwrap(); } }
        b
    }

    #[test]
    fn moments_follow_the_score() {
        let at = |seq: &[(Team, usize)]| moment(&board(seq));
        assert_eq!(at(&[]), Moment::Start);
        assert_eq!(at(&[(A, 2)]), Moment::Serve);
        assert_eq!(at(&[(B, 1), (A, 4)]), Moment::Run(A, 4));
        assert_eq!(at(&[(B, 5), (A, 11)]), Moment::Rest(A));
        assert_eq!(at(&[(A, 11), (B, 11)]), Moment::Run(B, 11), "đội thứ hai chạm 11 thì không nghỉ nữa");
        assert_eq!(at(&[(A, 20)]), Moment::GamePoint(Some(A)));
        assert_eq!(at(&[(A, 21)]), Moment::Game(A));
        assert_eq!(at(&[(A, 21), (A, 2)]), Moment::Serve, "chuỗi điểm không nối sang ván mới");
        assert_eq!(at(&[(A, 21), (B, 20)]), Moment::GamePoint(Some(B)));
        assert_eq!(at(&[(A, 21), (B, 5), (A, 20)]), Moment::MatchPoint(Some(A)));
        assert_eq!(at(&[(A, 21), (B, 21), (A, 11)]), Moment::Ends);
        assert_eq!(at(&[(A, 21), (B, 21), (A, 21)]), Moment::Won(A));
        // 29 đều: ai ghi điểm cũng xong ván; ván ba thì cũng xong trận.
        let mut b = board(&[(A, 20), (B, 20)]);
        for _ in 0..9 { b.point(A).unwrap(); b.point(B).unwrap(); }
        assert_eq!(moment(&b), Moment::GamePoint(None));
    }

    #[test]
    fn story_only_from_real_rallies() {
        let f = scoring::Format::bwf(Kind::Singles);
        // Ván 1: A bị dẫn 3-9 rồi thắng 21-9. Ván 2: B có 20-19, A gỡ rồi thắng 22-20.
        let b = board(&[(A, 3), (B, 9), (A, 18), (A, 19), (B, 20), (A, 3)]);
        let s = b.state();
        assert_eq!(s.finished_games, vec![(21, 9), (22, 20)]);
        let x = story(&f, A, &s.finished_games, &b.rallies).unwrap();
        assert_eq!(x.comeback, Some((A, 1, 3, 9)));
        assert_eq!(x.saved, Some((A, 2, 1)));
        assert_eq!(x.run, Some((B, 20, 2)));
        assert_eq!(x.serve.iter().map(|v| v.1).sum::<u32>() as usize, b.rallies.len());
        assert_eq!(story(&f, A, &[(21, 9), (21, 9)], &b.rallies), None, "tỷ số đã sửa thì không khớp pha cũ");
        assert_eq!(story(&f, A, &[(21, 9), (21, 9)], &[]), None);
    }
}
