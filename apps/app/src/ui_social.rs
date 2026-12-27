//! Tài khoản, bạn bè, tạo trận, xếp hạng, hồ sơ — LOCAL_FIRST mục 10.

use crate::card::{BannerPicker, Bg, Credits, HANDS, PlayerHero, SELF_AXES, STYLES, SkillCard};
use crate::fun::{DuelCard, SeasonBoard, share_player};
use crate::game::{self, AVATARS, EloChart, Emblem, Ic, PlayerRow, TierBadge, Who};
use crate::{Screen, WEB, backend, ctx, fmt, net, ui_connect};
use badminton_core::event::{Body, Card, Mode, new_match_id};
use badminton_core::identity::{AccountId, display_name};
use badminton_core::state::FriendStatus;
use dioxus::prelude::*;
use scoring::{Format, Kind};

#[component]
pub fn Onboarding(done: Signal<bool>) -> Element {
    let c = ctx();
    let mut name = use_signal(String::new);
    let mut avatar = use_signal(|| "🏸".to_string());
    let mut restore = use_signal(|| false);
    let mut login = use_signal(|| false);
    let mut password = use_signal(String::new);
    let mut phrase = use_signal(String::new);
    let mut created = use_signal(|| None::<String>);

    if let Some(p) = created() {
        let words: Vec<String> = p.split_whitespace().map(String::from).collect();
        return rsx! {
            div { class: "content",
                h1 { "Mã khôi phục" }
                p { "Đây là 12 từ khôi phục tài khoản. " b { "Hãy chép ra giấy và cất kỹ." } }
                p { class: "muted small", "Mất điện thoại thì nhập 12 từ này trên máy mới để lấy lại tài khoản, ELO và lịch sử đấu (đồng bộ lại từ bạn bè). Ai có 12 từ này cũng chiếm được tài khoản — đừng gửi cho ai." }
                div { class: "phrase",
                    for (i, w) in words.iter().enumerate() {
                        span { key: "{i}", "{i + 1}. {w}" }
                    }
                }
                button { class: "primary big", onclick: move |_| { net::start(); c.refresh(); done.set(true) }, "Tôi đã chép lại — vào app" }
            }
        };
    }

    rsx! {
        div { class: "content",
            section { class: "splash",
                Bg { k: "smash" }
                h1 { "Badminton " b { "AI" } }
                p { "Lập kèo. Bấm điểm. Leo hạng." }
            }
            p { class: "muted small", "Ghi trận, leo hạng ELO cùng bạn bè. Dữ liệu nằm trên máy bạn, tài khoản nhóm tự đồng bộ khi có mạng." }
            ui_connect::InstallHint {}
            div { class: "card signin",
            div { class: "seg",
                button { class: if !restore() && !login() { "on" } else { "" }, onclick: move |_| { restore.set(false); login.set(false) }, "Tạo mới" }
                button { class: if login() { "on" } else { "" }, onclick: move |_| { restore.set(false); login.set(true) }, "Đăng nhập" }
                button { class: if restore() { "on" } else { "" }, onclick: move |_| { restore.set(true); login.set(false) }, "Khôi phục" }
            }
            if login() {
                label { "Tên" }
                input { value: "{name}", placeholder: "Gõ có dấu hay không dấu đều được", autocapitalize: "none", oninput: move |e| name.set(e.value()) }
                label { "Mật khẩu" }
                input { r#type: "password", value: "{password}", oninput: move |e| password.set(e.value()) }
                p { class: "muted small", "Dành cho tài khoản nhóm đã tạo sẵn." }
            } else if restore() {
                label { "12 từ khôi phục" }
                textarea { value: "{phrase}", placeholder: "word1 word2 … word12", oninput: move |e| phrase.set(e.value()) }
                label { "Tên hiển thị (để trống = lấy lại tên cũ khi đồng bộ)" }
                input { value: "{name}", oninput: move |e| name.set(e.value()) }
            } else {
                label { "Tên hiển thị" }
                input { value: "{name}", placeholder: "Ví dụ: Minh", maxlength: "24", oninput: move |e| name.set(e.value()) }
                label { "Ảnh đại diện" }
                div { class: "avatars",
                    for a in AVATARS {
                        button { key: "{a}", class: if avatar() == a { "on" } else { "" }, "aria-label": "{a}", onclick: move |_| avatar.set(a.to_string()), Emblem { e: a, size: 46 } }
                    }
                }
                p { class: "muted small", "Tên của bạn sẽ có dạng Tên#TAG (TAG sinh tự động), nên trùng tên với người khác cũng không sao. ID tài khoản không bao giờ đổi." }
            }
            button {
                class: "primary big",
                disabled: if login() { name().trim().is_empty() || password().is_empty() } else if restore() { phrase().split_whitespace().count() != 12 } else { name().trim().is_empty() },
                onclick: move |_| {
                    if login() {
                        match backend::login(&name(), &password()) {
                            Ok(_) => { net::start(); c.refresh(); done.set(true) }
                            Err(e) => c.say(format!("{e:#}")),
                        }
                        return;
                    }
                    let r = if restore() {
                        backend::create_account(Some(&phrase()), &name(), &avatar())
                    } else {
                        backend::create_account(None, &name(), &avatar())
                    };
                    match r {
                        Ok(_) if restore() => { net::start(); c.refresh(); done.set(true) }
                        Ok(_) => created.set(backend::store().recovery_phrase().ok().flatten()),
                        Err(e) => c.say(format!("{e:#}")),
                    }
                },
                if login() { "Vào app" } else if restore() { "Khôi phục tài khoản" } else { "Tạo tài khoản" }
            }
            }
        }
    }
}

#[component]
pub fn Friends() -> Element {
    let c = ctx();
    let st = (c.st)();
    let _ = (c.tick)();
    let Some(me) = backend::identity().map(|i| i.account()) else { return rsx! {} };
    let incoming = st.incoming_requests(&me);
    let friends = st.friends_of(&me);
    let (nearby, err) = {
        let s = net::shared();
        let mut seen = std::collections::BTreeMap::new();
        for p in s.peers.values() {
            if p.last_seen.elapsed().as_secs() < net::ALIVE_S && p.account != me.to_hex() {
                seen.insert(p.account.clone(), p.name.clone());
            }
        }
        (seen.into_iter().collect::<Vec<_>>(), s.error.clone())
    };
    let cloud = crate::cloud::status();
    let online: Vec<String> = nearby.iter().map(|x| x.0.clone()).collect();
    let rules = rating::Ruleset::v1();
    rsx! {
        h1 { "Bạn bè" }
        p { class: "muted small", "Tên của bạn: " b { "{st.display(&me)}" } }
        if !incoming.is_empty() {
            h2 { "Lời mời kết bạn" }
            div { class: "card list",
                for p in incoming {
                    div { class: "item", key: "{p}",
                        Who { p, size: 42 }
                        b { class: "grow nm", "{st.display(&p)}" }
                        button { class: "primary", onclick: move |_| { if c.act(Body::FriendAccepted { from: p }) { c.say("Đã thành bạn bè") } }, "Đồng ý" }
                        button { "aria-label": "Từ chối", onclick: move |_| { c.act(Body::FriendDeclined { from: p }); }, Ic { n: "x" } }
                    }
                }
            }
        }
        if cloud.on {
            div { class: "card list", div { class: "item",
                i { class: if cloud.ready > 0 { "led on" } else { "led" } }
                div { class: "grow",
                    b { if cloud.ready > 0 { "Tự đồng bộ đang bật" } else { "Đang chờ mạng" } }
                    div { class: "muted small", if cloud.waiting > 0 { "Còn dữ liệu chờ gửi. Hãy để app mở thêm vài giây." } else { "Mở app khi có mạng là dữ liệu tự gửi và tự về, không cần quét mã." } }
                }
            } }
        }
        details { class: "nearby", open: !cloud.on,
        summary { if cloud.on { "Nối thẳng hai máy (dự phòng, người ngoài nhóm)" } else { "Kết nối" } }
        if WEB { ui_connect::Connect {} }
        h2 { if WEB { "Đang kết nối" } else { "Quanh đây (cùng WiFi)" } }
        div { class: "card list",
            if let Some(e) = err { p { class: "small", style: "color:var(--bad)", "{e}" } }
            if nearby.is_empty() {
                p { class: "muted small", if WEB { "Chưa nối với ai. Dùng nút kết nối bên trên để đồng bộ với máy của bạn bè." } else { "Chưa thấy ai. Hai máy cần mở app và cùng một mạng WiFi. Lần đầu điện thoại có thể hỏi quyền “Mạng cục bộ”, hãy cho phép." } }
            }
            for (acc_hex, name) in nearby {
                {
                    let acc = AccountId::from_hex(&acc_hex);
                    let status = acc.map(|a| st.friend_status(&me, &a)).unwrap_or(FriendStatus::None);
                    rsx! {
                        div { class: "item", key: "{acc_hex}",
                            if let Some(a) = acc { Who { p: a, size: 42 } }
                            b { class: "grow nm", "{name}" }
                            match status {
                                FriendStatus::Friends => rsx! { span { class: "pill ok", "Bạn bè" } },
                                FriendStatus::Outgoing => rsx! { span { class: "pill warn", "Đã gửi lời mời" } },
                                FriendStatus::Incoming => rsx! { button { class: "primary", onclick: move |_| { if let Some(a) = acc { c.act(Body::FriendAccepted { from: a }); } }, "Đồng ý" } },
                                FriendStatus::None => rsx! { button { class: "primary", onclick: move |_| { if let Some(a) = acc { if c.act(Body::FriendRequested { to: a }) { c.say("Đã gửi lời mời kết bạn") } } }, "Kết bạn" } },
                            }
                        }
                    }
                }
            }
        }
        if !WEB { ui_connect::Connect {} }
        }
        h2 { "Danh sách bạn ({friends.len()})" }
        div { class: "card list",
            if friends.is_empty() { p { class: "muted small", "Chưa có bạn bè. Lần đầu kết bạn cần ở gần nhau, cùng WiFi." } }
            for f in friends {
                {
                    let h = st.head(&f, Kind::Singles, &rules);
                    let hd = st.head(&f, Kind::Doubles, &rules);
                    let on = online.contains(&f.to_hex());
                    rsx! {
                        PlayerRow { key: "{f}", p: f, sub: rsx! { i { class: if on { "led on" } else { "led" } } "Đơn {h.rating} · Đôi {hd.rating}" },
                            TierBadge { ix: game::tier_ix(h.rating, h.games), size: 38 }
                        }
                    }
                }
            }
        }
    }
}

/// Hồ sơ của một người bạn.
#[component]
pub fn PlayerPage(p: AccountId) -> Element {
    let c = ctx();
    let st = (c.st)();
    let mut ask = use_signal(|| false);
    let Some(me) = backend::identity().map(|i| i.account()) else { return rsx! {} };
    if p == me {
        return rsx! { Profile {} };
    }
    let friends = st.are_friends(&me, &p);
    rsx! {
        button { class: "back", onclick: move |_| c.go(Screen::Friends), Ic { n: "back" } "Bạn bè" }
        div { class: "cols",
            div { PlayerHero { p } DuelCard { p } SkillCard { p } }
            div { Career { p } }
        }
        p { class: "muted small", "Số liệu tính từ các trận đã đồng bộ về máy bạn." }
        if friends {
            if ask() {
                div { class: "card",
                    p { "Huỷ kết bạn với {st.name(&p)}?" }
                    div { class: "row",
                        button { class: "danger grow", onclick: move |_| { if c.act(Body::Unfriended { other: p }) { c.go(Screen::Friends) } }, "Huỷ kết bạn" }
                        button { class: "grow", onclick: move |_| ask.set(false), "Thôi" }
                    }
                }
            } else {
                button { class: "ghost small", onclick: move |_| ask.set(true), "Huỷ kết bạn" }
            }
        }
    }
}

/// Đường ELO và huy chương — phần chung của hồ sơ mình và bạn bè.
#[component]
fn Career(p: AccountId) -> Element {
    let c = ctx();
    let st = (c.st)();
    let me = backend::identity().map(|i| i.account()).unwrap_or(p);
    let rules = rating::Ruleset::v1();
    let medals = game::stats(&st, &me, &p, None).medals;
    let got = medals.iter().filter(|m| m.3).count();
    rsx! {
        for (k, title) in [(Kind::Singles, "ELO đánh đơn"), (Kind::Doubles, "ELO đánh đôi")] {
            {
                let links = st.ledger(&p, k).to_vec();
                let mut pts: Vec<i32> = links.iter().map(|l| l.after).collect();
                pts.insert(0, links.first().map(|l| l.before).unwrap_or(rules.initial));
                let cut = pts.len().saturating_sub(31);
                let pts = pts.split_off(cut);
                rsx! {
                    h2 { "{title}" }
                    div { class: "card",
                        if links.is_empty() { p { class: "muted small", "Chưa có trận xếp hạng nào. Điểm khởi đầu {rules.initial}." } }
                        else {
                            EloChart { points: pts }
                            details {
                                summary { class: "muted small", "Từng trận" }
                                for l in links.iter().rev().take(10) {
                                    div { class: "row spread small ledger", key: "{l.match_id}",
                                        span { class: "muted", "Trận {l.games_after}" }
                                        span { class: "num", "{l.before} → {l.after}" }
                                        span { class: if l.delta >= 0 { "elo-up" } else { "elo-down" }, if l.delta >= 0 { "+{l.delta}" } else { "−{-l.delta}" } }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        h2 { "Huy chương ({got}/{medals.len()})" }
        div { class: "medals",
            for (icon, title, how, on) in medals {
                div { key: "{title}", class: if on { "medal on" } else { "medal" },
                    span { class: "mi", Ic { n: icon } }
                    b { "{title}" }
                    span { class: "muted", "{how}" }
                }
            }
        }
    }
}

#[component]
pub fn NewMatch() -> Element {
    let c = ctx();
    let st = (c.st)();
    let Some(me) = backend::identity().map(|i| i.account()) else { return rsx! {} };
    let mut kind = use_signal(|| Kind::Singles);
    let mut ranked = use_signal(|| true);
    let mut mode = use_signal(|| Mode::Referee);
    let mut owner_plays = use_signal(|| true);
    let mut picked = use_signal(Vec::<AccountId>::new);
    let friends = st.friends_of(&me);
    let need = badminton_core::state::Match::required_players(kind()) - usize::from(owner_plays());
    let ok = picked().len() == need;
    let rules = rating::Ruleset::v1();
    let slots = badminton_core::state::Match::required_players(kind());
    let mut seats: Vec<Option<AccountId>> = if owner_plays() { vec![Some(me)] } else { vec![] };
    seats.extend(picked().into_iter().map(Some));
    seats.resize(slots, None);
    rsx! {
        h1 { "Chọn chế độ" }
        div { class: "modes",
            for (k, title, sub, icon) in [(Kind::Singles, "Đánh đơn", "1 đấu 1", "user"), (Kind::Doubles, "Đánh đôi", "2 đấu 2", "friends")] {
                button { key: "{title}", class: if kind() == k { "mode on" } else { "mode" }, onclick: move |_| { kind.set(k); picked.set(vec![]) },
                    Bg { k: if k == Kind::Singles { "smash" } else { "arena" } }
                    Ic { n: icon }
                    b { "{title}" }
                    span { "{sub}" }
                }
            }
        }
        div { class: "card",
            div { class: "seg",
                button { class: if ranked() { "on" } else { "" }, onclick: move |_| ranked.set(true), Ic { n: "trophy" } "Xếp hạng" }
                button { class: if !ranked() { "on" } else { "" }, onclick: move |_| ranked.set(false), Ic { n: "handshake" } "Giao hữu" }
            }
            div { class: "seg",
                button { class: if mode() == Mode::Referee { "on" } else { "" }, onclick: move |_| mode.set(Mode::Referee), Ic { n: "whistle" } "Bấm điểm" }
                button { class: if mode() == Mode::AutoRecord { "on" } else { "" }, onclick: move |_| mode.set(Mode::AutoRecord), Ic { n: "camera" } "Quay video" }
            }
            div { class: "seg",
                button { class: if owner_plays() { "on" } else { "" }, onclick: move |_| { owner_plays.set(true); picked.set(vec![]) }, "Tôi cùng chơi" }
                button { class: if !owner_plays() { "on" } else { "" }, onclick: move |_| { owner_plays.set(false); picked.set(vec![]) }, "Tôi làm trọng tài" }
            }
            p { class: "muted small",
                if ranked() { "Lưu kết quả là tính ELO ngay. " } else { "Không tính ELO. " }
                if mode() == Mode::Referee { "Bấm điểm từng pha, app tự tính luật BWF. Sau trận vẫn thêm video được." }
                else { "Quay cả trận rồi nhập tỷ số. Video nằm trong máy, chỉ phân tích khi bạn bấm." }
            }
        }
        h2 { "Đội hình ({seats.iter().flatten().count()}/{slots})" }
        div { class: "seats", style: "--n:{slots}",
            for (i, s) in seats.into_iter().enumerate() {
                match s {
                    Some(p) => rsx! {
                        div { key: "{i}", class: "seat on",
                            Bg { k: backend::banner(&st, &p) }
                            Who { p, size: 42, frame: "gold" }
                            b { "{st.name(&p)}" }
                            span { class: "muted", if p == me { "Bạn" } else { "{st.head(&p, kind(), &rules).rating}" } }
                        }
                    },
                    None => rsx! { div { key: "{i}", class: "seat", span { class: "hole", Ic { n: "plus" } } b { "Trống" } span { class: "muted", "Chọn bên dưới" } } },
                }
            }
        }
        p { class: "muted small", "Chỉ cần máy này. Người khác không phải mở app hay bấm đồng ý." }
        h2 { "Chọn người chơi" }
        div { class: "card list",
            if friends.is_empty() {
                p { class: "muted small", "Bạn chưa có bạn bè. Chỉ chọn được người trong danh sách bạn bè (kết bạn ở tab Bạn bè)." }
            }
            for f in friends {
                {
                    let on = picked().contains(&f);
                    let h = st.head(&f, kind(), &rules);
                    rsx! {
                        div { class: "item", key: "{f}",
                            Who { p: f, size: 42 }
                            div { class: "grow", div { class: "nm", "{st.name(&f)}" } div { class: "muted small", "{h.rating} · {fmt::tier(h.rating, h.games)}" } }
                            button {
                                class: if on { "picked" } else { "" },
                                disabled: !on && picked().len() >= need,
                                onclick: move |_| {
                                    let mut v = picked();
                                    if let Some(i) = v.iter().position(|x| *x == f) { v.remove(i); } else { v.push(f); }
                                    picked.set(v);
                                },
                                if on { Ic { n: "check" } "Đã chọn" } else { "Chọn" }
                            }
                        }
                    }
                }
            }
        }
        button {
            class: "primary cta stick",
            disabled: !ok,
            onclick: move |_| {
                let mid = new_match_id();
                let body = Body::MatchCreated {
                    match_id: mid.clone(),
                    kind: kind(),
                    ranked: ranked(),
                    mode: mode(),
                    format: Format::bwf(kind()),
                    invited: picked(),
                    owner_plays: owner_plays(),
                };
                if c.act(body) {
                    picked.set(vec![]);
                    c.go(Screen::Match(mid));
                }
            },
            if ok { "Xếp đội" } else { "Chọn thêm {need - picked().len()} người" }
        }
    }
}

#[component]
pub fn Ranking() -> Element {
    let c = ctx();
    let st = (c.st)();
    let Some(me) = backend::identity().map(|i| i.account()) else { return rsx! {} };
    let mut kind = use_signal(|| Kind::Singles);
    let rules = rating::Ruleset::v1();
    let board = st.leaderboard(&me, kind(), &rules);
    let podium: Vec<_> = if board.len() >= 3 { vec![(2, board[1]), (1, board[0]), (3, board[2])] } else { vec![] };
    let skip = if podium.is_empty() { 0 } else { 3 };
    let mine = st.head(&me, kind(), &rules);
    let my_ix = game::tier_ix(mine.rating, mine.games);
    rsx! {
        h1 { "Bảng xếp hạng" }
        div { class: "seg",
            button { class: if kind() == Kind::Singles { "on" } else { "" }, onclick: move |_| kind.set(Kind::Singles), "Đánh đơn" }
            button { class: if kind() == Kind::Doubles { "on" } else { "" }, onclick: move |_| kind.set(Kind::Doubles), "Đánh đôi" }
        }
        if !podium.is_empty() {
            div { class: "podium",
                for (n, (p, r, g)) in podium {
                    button { key: "{p}", class: "step s{n}", onclick: move |_| c.go(Screen::Player(p)),
                        Bg { k: backend::banner(&st, &p) }
                        if n == 1 { Ic { n: "crown" } }
                        Who { p, size: if n == 1 { 54 } else { 42 }, frame: "white" }
                        b { "{st.name(&p)}" }
                        span { class: "plinth", i { "{n}" } span { class: "num", "{r}" } span { class: "small", "{fmt::tier(r, g)}" } }
                    }
                }
            }
        }
        div { class: "card list",
            for (i, (p, r, g)) in board.into_iter().enumerate().skip(skip) {
                div { key: "{p}", class: if p == me { "ladder me" } else { "ladder" },
                    span { class: "rank", "{i + 1}" }
                    PlayerRow { p, sub: rsx! { "{fmt::tier(r, g)}" }, TierBadge { ix: game::tier_ix(r, g), size: 34 } span { class: "num big-num", "{r}" } }
                }
            }
        }
        SeasonBoard { kind: kind() }
        h2 { "Các bậc hạng" }
        div { class: "tiers",
            for (i, t) in game::TIERS.iter().enumerate() {
                div { key: "{i}", class: if my_ix == Some(i) { "tier on" } else { "tier" },
                    TierBadge { ix: Some(i), size: 58 }
                    b { "{t.name}" }
                    span { class: "muted num", if i == 0 { "dưới {rules.tiers[1].min_rating}" } else { "{rules.tiers[i].min_rating}" } }
                }
            }
        }
        p { class: "muted small", "Chỉ trận Xếp hạng mới tính ELO, tính ngay khi lưu kết quả. 10 trận đầu là giai đoạn phân hạng, điểm thay đổi nhanh hơn. Bảng chỉ gồm bạn bè; điểm của người lâu chưa đồng bộ có thể chưa mới nhất." }
    }
}

#[component]
pub fn Profile() -> Element {
    let c = ctx();
    let st = (c.st)();
    let _ = (c.tick)();
    let Some(id) = backend::identity() else { return rsx! {} };
    let me = id.account();
    let mut name = use_signal(|| st.name(&me));
    let mut avatar = use_signal(|| st.avatar(&me));
    let card = st.accounts.get(&me).map(|a| a.card.clone()).unwrap_or_default();
    let banner = use_signal(|| backend::banner(&st, &me));
    let mut motto = use_signal(|| card.motto.clone());
    let mut style = use_signal(|| card.style.clone());
    let mut hand = use_signal(|| card.hand.clone());
    let mut skills = use_signal(|| card.skills);
    let mut show_phrase = use_signal(|| false);
    let (port, log, peers) = {
        let s = net::shared();
        (s.port, s.log.iter().take(8).cloned().collect::<Vec<_>>(), s.peers.values().filter(|p| p.last_seen.elapsed().as_secs() < net::ALIVE_S).count())
    };
    let devices: Vec<(String, bool)> = st
        .accounts
        .get(&me)
        .map(|a| a.devices.iter().map(|(d, i)| (format!("{} ({})", i.label, &d.to_hex()[..6]), i.revoked_at.is_some())).collect())
        .unwrap_or_default();
    rsx! {
        div { class: "cols",
        div {
        PlayerHero { p: me }
        button { class: "primary big", onclick: move |_| share_player(c, me), Ic { n: "share" } "Khoe thẻ của bạn" }
        SkillCard { p: me }
        }
        div {
        Career { p: me }
        h2 { "Cài đặt" }
        details { class: "card",
            summary { Ic { n: "edit" } "Trang trí thẻ" }
            label { "Ảnh nền" }
            BannerPicker { value: banner }
            label { "Câu nói của bạn" }
            input { value: "{motto}", maxlength: "60", placeholder: "Ví dụ: Còn cầu còn đập", oninput: move |e| motto.set(e.value()) }
            label { "Lối đánh" }
            div { class: "row wrap",
                for x in STYLES { button { key: "{x}", class: if style() == x { "picked" } else { "" }, onclick: move |_| style.set(if style() == x { String::new() } else { x.into() }), "{x}" } }
            }
            label { "Tay thuận" }
            div { class: "row",
                for x in HANDS { button { key: "{x}", class: if hand() == x { "picked grow" } else { "grow" }, onclick: move |_| hand.set(if hand() == x { String::new() } else { x.into() }), "{x}" } }
            }
            label { "Tự chấm kỹ năng" }
            if let Some(v) = skills() {
                div { class: "sliders",
                    for i in 0..6 {
                        div { key: "{i}", style: "display:contents",
                        span { "{SELF_AXES[i]}" }
                        input { r#type: "range", min: "1", max: "99", value: "{v[i]}", "aria-label": SELF_AXES[i],
                            oninput: move |e| if let (Ok(x), Some(mut v)) = (e.value().parse::<u8>(), skills()) { v[i] = x; skills.set(Some(v)) } }
                        b { "{v[i]}" }
                        }
                    }
                }
                button { onclick: move |_| skills.set(None), "Bỏ tự chấm" }
            } else {
                button { onclick: move |_| skills.set(Some([50; 6])), Ic { n: "plus" } "Bắt đầu chấm" }
            }
            label { "Tên hiển thị" }
            input { value: "{name}", maxlength: "24", oninput: move |e| name.set(e.value()) }
            p { class: "muted small", "Sẽ hiện là {display_name(&name(), &me)}. Đổi tên không đổi ID: lịch sử, ELO và bạn bè vẫn giữ nguyên." }
            label { "Huy hiệu" }
            div { class: "avatars",
                for a in AVATARS {
                    button { key: "{a}", class: if avatar() == a { "on" } else { "" }, "aria-label": "{a}", onclick: move |_| avatar.set(a.to_string()), Emblem { e: a, size: 46 } }
                }
            }
            button { class: "primary big", onclick: move |_| {
                let card = Card { banner: banner(), motto: motto(), hand: hand(), style: style(), skills: skills() };
                if c.act(Body::ProfileUpdated { name: name(), avatar: avatar(), card: Some(card) }) { c.say("Đã lưu thẻ của bạn") }
            }, "Lưu thẻ" }
        }
        details { class: "card list",
            summary { Ic { n: "device" } "Thiết bị của tài khoản" }
            for (d, revoked) in devices {
                div { class: "item", key: "{d}", span { class: "grow", "{d}" } if revoked { span { class: "pill bad", "đã thu hồi" } } }
            }
            p { class: "muted small", "Dùng cùng tài khoản trên máy khác (ví dụ laptop làm trạm phân tích): chọn “Khôi phục” và nhập 12 từ (hoặc “Đăng nhập” nếu là tài khoản nhóm)." }
        }
        details { class: "card small",
            summary { Ic { n: "sync" } "Đồng bộ" }
            for l in crate::cloud::lines() { div { key: "{l}", class: "muted", "{l}" } }
            p { if WEB { "Đang nối thẳng với {peers} máy" } else { "Đang mở cổng {port} · thấy {peers} máy quanh đây" } }
            for (i, l) in log.into_iter().enumerate() { div { key: "{i}", class: "muted", "{l}" } }
            if !WEB { button { onclick: move |_| { net::kick(); c.say("Đang đồng bộ…") }, "Đồng bộ ngay" } }
        }
        details { class: "card",
            summary { Ic { n: "lock" } "Mã khôi phục" }
            if show_phrase() {
                div { class: "phrase",
                    for (i, w) in backend::store().recovery_phrase().ok().flatten().unwrap_or_default().split_whitespace().enumerate() {
                        span { key: "{i}", "{i + 1}. {w}" }
                    }
                }
                button { onclick: move |_| show_phrase.set(false), "Ẩn" }
            } else {
                p { class: "muted small", "12 từ khôi phục là chìa khoá duy nhất của tài khoản. Đừng cho ai xem." }
                button { onclick: move |_| show_phrase.set(true), "Xem 12 từ khôi phục" }
            }
        }
        Credits {}
        }
        }
        p { class: "muted small center", "Dữ liệu: {backend::data_dir().display()}" }
    }
}
