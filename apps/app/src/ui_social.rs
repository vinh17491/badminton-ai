//! Tài khoản, bạn bè, tạo trận, xếp hạng, hồ sơ — LOCAL_FIRST mục 10.

use crate::card::{Art, BannerPicker, Bg, Credits, HANDS, PlayerCard, PlayerHero, SELF_AXES, STYLES, SkillCard};
use crate::ui_feed::Led;
use crate::fun::{self, DuelCard, SeasonBoard, share_player};
use crate::game::{self, AVATARS, EloChart, Emblem, Ic, TierBadge, Who};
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
    let mut peek = use_signal(|| false);
    let ready = if login() { !name().trim().is_empty() && !password().is_empty() } else if restore() { phrase().split_whitespace().count() == 12 } else { !name().trim().is_empty() };
    let submit = move || {
        if login() {
            match backend::login(&name(), &password()) {
                Ok(_) => { net::start(); c.refresh(); done.set(true) }
                Err(e) => c.say(format!("{e:#}")),
            }
            return;
        }
        let r = if restore() { backend::create_account(Some(&phrase()), &name(), &avatar()) } else { backend::create_account(None, &name(), &avatar()) };
        match r {
            Ok(_) if restore() => { net::start(); c.refresh(); done.set(true) }
            Ok(_) => created.set(backend::store().recovery_phrase().ok().flatten()),
            Err(e) => c.say(format!("{e:#}")),
        }
    };
    let enter = move |e: KeyboardEvent| if e.key() == Key::Enter && ready { let mut go = submit; go() };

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
        div { class: "content gate",
            section { class: "splash",
                Bg { k: "smash", clip: true }
                Art { k: "rally" }
                h1 { "Badminton " b { "AI" } }
                p { "Lập kèo. Bấm điểm. Leo hạng." }
                // Thẻ của người sắp vào sân, đổi theo tên và huy hiệu đang gõ.
                div { class: "pass", "aria-hidden": "true",
                    Bg { k: "arena" }
                    span { class: "pass-e", b { "{rating::Ruleset::v1().initial}" } small { "ELO khởi đầu" } }
                    Emblem { e: avatar(), size: 92, frame: "white" }
                    b { class: "pass-n", if name().trim().is_empty() { "Tên bạn" } else { "{name().trim()}" } }
                    span { class: "pass-f", "Thẻ người chơi" }
                }
            }
            div { class: "gateform",
            h2 { if login() { "Vào sân thôi" } else if restore() { "Lấy lại tài khoản" } else { "Tạo thẻ người chơi" } }
            ui_connect::InstallHint {}
            div { class: "card signin",
            div { class: "seg",
                button { class: if !restore() && !login() { "on" } else { "" }, onclick: move |_| { restore.set(false); login.set(false) }, "Tạo mới" }
                button { class: if login() { "on" } else { "" }, onclick: move |_| { restore.set(false); login.set(true) }, "Đăng nhập" }
                button { class: if restore() { "on" } else { "" }, onclick: move |_| { restore.set(true); login.set(false) }, "Khôi phục" }
            }
            if login() {
                label { "Tên" }
                input { value: "{name}", placeholder: "Gõ có dấu hay không dấu đều được", autocapitalize: "none", oninput: move |e| name.set(e.value()), onkeydown: enter }
                label { "Mật khẩu" }
                div { class: "peek",
                    input { r#type: if peek() { "text" } else { "password" }, value: "{password}", autocapitalize: "none", oninput: move |e| password.set(e.value()), onkeydown: enter }
                    button { "aria-pressed": peek(), onclick: move |_| peek.toggle(), if peek() { "Ẩn" } else { "Hiện" } }
                }
                p { class: "muted small", "Dành cho tài khoản nhóm đã tạo sẵn." }
            } else if restore() {
                label { "12 từ khôi phục" }
                textarea { value: "{phrase}", placeholder: "word1 word2 … word12", oninput: move |e| phrase.set(e.value()) }
                label { "Tên hiển thị (để trống = lấy lại tên cũ khi đồng bộ)" }
                input { value: "{name}", oninput: move |e| name.set(e.value()) }
            } else {
                label { "Tên hiển thị" }
                input { value: "{name}", placeholder: "Ví dụ: Minh", maxlength: "24", oninput: move |e| name.set(e.value()), onkeydown: enter }
                label { "Huy hiệu" }
                div { class: "avatars",
                    for a in AVATARS {
                        button { key: "{a}", class: if avatar() == a { "on" } else { "" }, "aria-label": "{a}", onclick: move |_| avatar.set(a.to_string()), Emblem { e: a, size: 46 } }
                    }
                }
                p { class: "muted small", "Tên của bạn sẽ có dạng Tên#TAG (TAG sinh tự động), nên trùng tên với người khác cũng không sao. ID tài khoản không bao giờ đổi." }
            }
            button {
                class: "primary big",
                disabled: !ready,
                onclick: move |_| { let mut go = submit; go() },
                if login() { "Vào app" } else if restore() { "Khôi phục tài khoản" } else { "Tạo tài khoản" }
            }
            }
            p { class: "muted small", "Dữ liệu nằm trên máy bạn. Tài khoản nhóm tự đồng bộ khi có mạng." }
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
    let cloud = crate::cloud::status();
    rsx! {
        div { class: "pagehead", h1 { "Bạn bè" } p { "Tên của bạn: " b { "{st.display(&me)}" } } }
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
        if !cloud.on { Nearby {} }
        if friends.is_empty() {
            div { class: "card empty", Art { k: "shuttle" } b { "Chưa có bạn bè" } p { class: "muted small", "Lần đầu kết bạn cần ở gần nhau, cùng WiFi." } }
        }
        div { class: "pgrid", for f in friends { PlayerCard { key: "{f}", p: f } } }
        fun::GroupBoard {}
    }
}

/// Nối thẳng hai máy trong WiFi hoặc bằng mã QR (người ngoài nhóm, hoặc để chuyển ảnh).
#[component]
fn Nearby() -> Element {
    let c = ctx();
    let st = (c.st)();
    let _ = (c.tick)();
    let Some(me) = backend::identity().map(|i| i.account()) else { return rsx! {} };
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
    rsx! {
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
        div { class: "cols three",
            div { PlayerHero { p }
                if friends { button { class: "primary big", onclick: move |_| challenge(c, p), Ic { n: "play" } "Đấu với {st.name(&p)}" } }
            }
            div { SkillCard { p } }
            div { DuelCard { p } EloPanel { p } }
        }
        MedalShelf { p }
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

/// Đường ELO đơn và đôi trong một khối — phần chung của hồ sơ mình và bạn bè.
#[component]
fn EloPanel(p: AccountId) -> Element {
    let c = ctx();
    let st = (c.st)();
    let rules = rating::Ruleset::v1();
    rsx! {
        div { class: "card elos",
            for (k, title) in [(Kind::Singles, "ELO đánh đơn"), (Kind::Doubles, "ELO đánh đôi")] {
                {
                    let links = st.ledger(&p, k).to_vec();
                    let mut pts: Vec<i32> = links.iter().map(|l| l.after).collect();
                    pts.insert(0, links.first().map(|l| l.before).unwrap_or(rules.initial));
                    let cut = pts.len().saturating_sub(31);
                    let pts = pts.split_off(cut);
                    let peak = links.iter().map(|l| l.after).max();
                    rsx! {
                        section { key: "{title}",
                            div { class: "row spread", h3 { "{title}" } if let Some(x) = peak { span { class: "muted small", "Cao nhất {x}" } } }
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
        }
    }
}

/// Tủ huy chương: đã có đứng trước, chưa có thì hiện còn bao xa (khi đếm được).
#[component]
fn MedalShelf(p: AccountId) -> Element {
    let st = (ctx().st)();
    let me = backend::identity().map(|i| i.account()).unwrap_or(p);
    let s = game::stats(&st, &me, &p, None);
    let got = s.medals.iter().filter(|m| m.3).count();
    let far = |title: &str| match title {
        "Bùng cháy" => Some((s.best, 3)),
        "Bất bại" => Some((s.best, 5)),
        "Chăm chỉ" => Some((s.total(), 10)),
        "Lão làng" => Some((s.total(), 50)),
        _ => None,
    };
    let mut medals = s.medals.clone();
    medals.sort_by_key(|m| !m.3);
    rsx! {
        section { class: "shelf",
            h2 { "Huy chương" small { "{got}/{medals.len()}" } }
            div { class: "medals",
                for (icon, title, how, on) in medals {
                    {
                        let part = far(title).filter(|_| !on);
                        let pct = part.map_or(if on { 100 } else { 0 }, |(a, b): (u32, u32)| a * 100 / b);
                        rsx! {
                            div { key: "{title}", class: if on { "medal on" } else { "medal" },
                                span { class: "mi",
                                    // Chu vi đúng 100 nên phần trăm là độ dài nét.
                                    svg { class: "prog", view_box: "0 0 35 35", circle { cx: "17.5", cy: "17.5", r: "15.9155" } }
                                    if pct > 0 && pct < 100 { svg { class: "prog", view_box: "0 0 35 35", circle { cx: "17.5", cy: "17.5", r: "15.9155", stroke_dasharray: "{pct} 100" } } }
                                    Ic { n: icon }
                                }
                                b { "{title}" }
                                span { class: "muted", "{how}" if let Some((a, b)) = part { " ({a}/{b})" } }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Người được chọn sẵn khi bấm "Đấu với …" ở trang khác. Chỉ điền giúp, không gửi gì cho họ.
static PRESET: GlobalSignal<Option<AccountId>> = Signal::global(|| None);
/// Kiểu trận chọn sẵn từ sảnh: (nội dung, mình có chơi không).
static WAY: GlobalSignal<Option<(Kind, bool)>> = Signal::global(|| None);

pub fn enter(c: crate::Ctx, way: (Kind, bool)) {
    *WAY.write() = Some(way);
    c.go(Screen::NewMatch);
}

pub fn challenge(c: crate::Ctx, p: AccountId) {
    *PRESET.write() = Some(p);
    c.go(Screen::NewMatch);
}

#[component]
pub fn NewMatch() -> Element {
    let c = ctx();
    let st = (c.st)();
    let Some(me) = backend::identity().map(|i| i.account()) else { return rsx! {} };
    let mut kind = use_signal(|| WAY.peek().map_or(Kind::Singles, |w| w.0));
    let mut ranked = use_signal(|| true);
    let mut mode = use_signal(|| Mode::Referee);
    let mut owner_plays = use_signal(|| WAY.peek().is_none_or(|w| w.1));
    let friends = st.friends_of(&me);
    let mut picked = use_signal(|| PRESET.peek().filter(|p| st.are_friends(&me, p)).into_iter().collect::<Vec<AccountId>>());
    use_effect(|| { *PRESET.write() = None; *WAY.write() = None });
    // Cách chia đội người dùng tự chọn; chưa chọn thì lấy cách cân nhất.
    let mut split = use_signal(|| None::<usize>);
    let slots = badminton_core::state::Match::required_players(kind());
    let need = slots - usize::from(owner_plays());
    let ok = picked().len() == need;
    let rules = rating::Ruleset::v1();
    let mut seated: Vec<AccountId> = if owner_plays() { vec![me] } else { vec![] };
    seated.extend(picked());
    let ways = fun::splits(&seated);
    let fair = if ways.len() > 1 { fun::fairest(&st, kind(), &seated) } else { 0 };
    let cur = split().unwrap_or(fair).min(ways.len().max(1) - 1);
    // Đủ người thì xếp chỗ đúng theo hai đội, để màn Xếp đội mở ra đã là cách chia này.
    let order: Vec<AccountId> = ways.get(cur).map(|(a, b)| [a.clone(), b.clone()].concat()).unwrap_or_else(|| seated.clone());
    let lineup = order.clone();
    let mut seats: Vec<Option<AccountId>> = order.into_iter().map(Some).collect();
    seats.resize(slots, None);
    let half = slots / 2;
    let left: Vec<AccountId> = friends.iter().filter(|f| !picked().contains(f)).copied().collect();
    let hint = if ok { None } else { fun::suggest(&st, kind(), &seated, &left, need - picked().len()) };
    let mut reset = move || { picked.set(vec![]); split.set(None) };
    rsx! {
        div { class: "pagehead", h1 { "Lập trận" } p { "Chỉ cần máy này. Người khác không phải mở app hay bấm đồng ý." } }
        div { class: "setup",
        div { class: "s-form",
        div { class: "modes",
            for (k, title, sub, icon) in [(Kind::Singles, "Đánh đơn", "1 đấu 1", "user"), (Kind::Doubles, "Đánh đôi", "2 đấu 2", "friends")] {
                button { key: "{title}", class: if kind() == k { "mode on" } else { "mode" }, "aria-pressed": kind() == k, onclick: move |_| { kind.set(k); reset() },
                    Bg { k: if k == Kind::Singles { "smash" } else { "shida" }, clip: true }
                    Ic { n: icon }
                    b { "{title}" }
                    span { "{sub}" }
                }
            }
        }
        div { class: "card rules",
            div { class: "seg",
                button { class: if ranked() { "on" } else { "" }, onclick: move |_| ranked.set(true), Ic { n: "trophy" } "Xếp hạng" }
                button { class: if !ranked() { "on" } else { "" }, onclick: move |_| ranked.set(false), Ic { n: "handshake" } "Giao hữu" }
            }
            div { class: "seg",
                button { class: if mode() == Mode::Referee { "on" } else { "" }, onclick: move |_| mode.set(Mode::Referee), Ic { n: "whistle" } "Bấm điểm" }
                button { class: if mode() == Mode::AutoRecord { "on" } else { "" }, onclick: move |_| mode.set(Mode::AutoRecord), Ic { n: "camera" } "Quay video" }
            }
            div { class: "seg",
                button { class: if owner_plays() { "on" } else { "" }, onclick: move |_| { owner_plays.set(true); reset() }, "Tôi cùng chơi" }
                button { class: if !owner_plays() { "on" } else { "" }, onclick: move |_| { owner_plays.set(false); reset() }, "Tôi làm trọng tài" }
            }
            p { class: "muted small",
                if ranked() { "Lưu kết quả là tính ELO ngay. " } else { "Không tính ELO. " }
                if mode() == Mode::Referee { "Bấm điểm từng pha, app tự tính luật BWF. Sau trận vẫn thêm video được." }
                else { "Quay cả trận rồi nhập tỷ số. Video nằm trong máy, chỉ phân tích khi bạn bấm." }
            }
        }
        div { class: "pickhead", h2 { "Chọn người chơi" }
            if let Some(h) = hint {
                button { class: "ghost", onclick: move |_| {
                    let mut v = picked();
                    v.extend(h.iter().copied());
                    picked.set(v);
                    fun::play("hit");
                }, Ic { n: "swap" } "Chọn kèo cân nhất" }
            }
        }
        if friends.is_empty() {
            div { class: "card empty", b { "Chưa có ai để chọn" } p { class: "muted small", "Chỉ chọn được người trong danh sách bạn bè." }
                button { class: "primary", onclick: move |_| c.go(Screen::Friends), Ic { n: "friends" } "Thêm bạn bè" } }
        }
        div { class: "picks",
            for f in friends {
                {
                    let on = picked().contains(&f);
                    let h = st.head(&f, kind(), &rules);
                    // Đánh đơn có mình chơi: cho biết luôn cơ hội của mình trước từng người.
                    let odds = (kind() == Kind::Singles && owner_plays()).then(|| fun::chance(&st, Kind::Singles, &[me], &[f]).0);
                    rsx! {
                        button { key: "{f}", class: if on { "pick on" } else { "pick" }, "aria-pressed": on,
                            disabled: !on && picked().len() >= need,
                            onclick: move |_| {
                                let mut v = picked();
                                if let Some(i) = v.iter().position(|x| *x == f) { v.remove(i); } else { v.push(f); }
                                picked.set(v);
                                split.set(None);
                                fun::play("hit");
                            },
                            Bg { k: backend::banner(&st, &f), clip: true }
                            if on { span { class: "pk-on", Ic { n: "check" } } }
                            b { "{st.name(&f)}" }
                            small { "{h.rating}" if let Some(o) = odds { span { "Bạn {o}%" } } }
                        }
                    }
                }
            }
        }
        }
        div { class: "s-line",
        h2 { "Đội hình ({seats.iter().flatten().count()}/{slots})" }
        div { class: if ok { "seats full" } else { "seats" }, style: "--n:{slots}",
            for (i, s) in seats.into_iter().enumerate() {
                match s {
                    Some(p) => rsx! {
                        div { key: "{i}{p}", class: if !ok { "seat on" } else if i < half { "seat on ta" } else { "seat on tb" },
                            Bg { k: backend::banner(&st, &p), clip: true }
                            Who { p, size: 42, frame: "white" }
                            b { "{st.name(&p)}" }
                            span { class: "muted", if p == me { "Bạn · " } "{st.head(&p, kind(), &rules).rating}" }
                        }
                    },
                    None => rsx! { div { key: "{i}", class: "seat", span { class: "hole", Ic { n: "plus" } } b { "Trống" } } },
                }
            }
            if ok { span { class: "vsword", "aria-hidden": "true", "VS" } }
        }
        Forecast { ways, cur, fair, kind: kind(), ranked: ranked(), pick: EventHandler::new(move |i| split.set(Some(i))) }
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
                    invited: lineup.iter().filter(|p| !(owner_plays() && **p == me)).copied().collect(),
                    owner_plays: owner_plays(),
                };
                if c.act(body) {
                    reset();
                    c.go(Screen::Match(mid));
                }
            },
            if ok { "Xếp đội" } else { "Chọn thêm {need - picked().len()} người" }
        }
        }
        }
    }
}

/// Dự đoán theo ELO trước khi vào trận. Đánh đôi thì so ba cách chia đội, bấm để đổi.
#[component]
fn Forecast(ways: Vec<(Vec<AccountId>, Vec<AccountId>)>, cur: usize, fair: usize, kind: Kind, ranked: bool, pick: EventHandler<usize>) -> Element {
    let st = (ctx().st)();
    let me = backend::identity().map(|i| i.account());
    let Some((a, b)) = ways.get(cur) else {
        return rsx! { div { class: "forecast wait", Ic { n: "scan" } span { "Đủ người là hiện cơ hội thắng theo ELO" if kind == Kind::Doubles { " và cách chia đội cân nhất" } "." } } };
    };
    let (odds, (up, down)) = fun::chance(&st, kind, a, b);
    let rules = rating::Ruleset::v1();
    let new = a.iter().chain(b).any(|p| st.head(p, kind, &rules).games == 0);
    let mine = me == a.first().copied();
    rsx! {
        div { class: "forecast",
            div { class: "fc-main",
                span { class: "fc-a", b { "{odds}%" } small { "{fmt::names(&st, a)}" } }
                span { class: "fc-b", b { "{100 - odds}%" } small { "{fmt::names(&st, b)}" } }
                div { class: "oddsbar", i { style: "width:{odds}%" } }
            }
            p { class: "small",
                "Cơ hội thắng theo ELO. "
                if ranked && mine { "Bạn thắng +{up}, thua −{-down} điểm. " }
                if new { "Có người chưa đánh trận nào nên con số này chỉ là điểm khởi đầu." }
            }
            if ways.len() > 1 {
                div { class: "ways",
                    for (i, (x, y)) in ways.iter().enumerate() {
                        button { key: "{i}", class: if i == cur { "way on" } else { "way" }, "aria-pressed": i == cur, onclick: move |_| pick.call(i),
                            span { "{fmt::names(&st, x)}" i { "gặp" } "{fmt::names(&st, y)}" }
                            if i == fair { em { "Cân nhất" } }
                            b { "{fun::chance(&st, kind, x, y).0}%" }
                        }
                    }
                }
            }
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
    let (board, bench) = fun::ladder(&st, &me, kind());
    // Bục luôn đủ ba bậc; chưa có người thì để trống chờ.
    let podium = [2usize, 1, 3].map(|n| (n, board.get(n - 1).copied()));
    let rest: Vec<_> = board.iter().enumerate().skip(3).map(|(i, x)| (i + 1, *x, board[i - 1].1 - x.1)).collect();
    let mine = st.head(&me, kind(), &rules);
    let my_ix = game::tier_ix(mine.rating, mine.games);
    // Đang phân hạng: đánh dấu bậc mà số điểm hiện tại rơi vào, ghi rõ là tạm tính.
    let soon = if my_ix.is_none() && mine.games > 0 { game::tier_ix(mine.rating, rules.provisional_games) } else { None };
    let word = fmt::kind(kind()).to_lowercase();
    rsx! {
        Led {}
        div { class: "pagehead", h1 { "Bảng xếp hạng" }
        div { class: "seg",
            button { class: if kind() == Kind::Singles { "on" } else { "" }, onclick: move |_| kind.set(Kind::Singles), "Đánh đơn" }
            button { class: if kind() == Kind::Doubles { "on" } else { "" }, onclick: move |_| kind.set(Kind::Doubles), "Đánh đôi" }
        } }
        div { class: "standings",
        div {
        div { class: "podium",
            for (n, x) in podium {
                if let Some((p, r, g)) = x {
                    button { key: "{n}{p}", class: "step s{n}", onclick: move |_| c.go(Screen::Player(p)),
                        Bg { k: backend::banner(&st, &p), clip: true }
                        if n == 1 { Art { k: "trophy" } Ic { n: "crown" } }
                        Who { p, size: if n == 1 { 54 } else { 42 }, frame: "white" }
                        b { "{st.name(&p)}" }
                        span { class: "plinth", i { "{n}" } span { class: "num", "data-n": "{r}", "{r}" } span { class: "small", "{fmt::tier(r, g)}" } }
                    }
                } else {
                    div { key: "{n}", class: "step ghost s{n}", Bg { k: ["smash", "chenlong", "gade"][n - 1], clip: true } b { if board.is_empty() && n == 1 { "Ai mở màn?" } else { "Còn trống" } } span { class: "plinth", i { "{n}" } span { class: "small", "Chờ người" } } }
                }
            }
        }
        div { class: "rungs",
            for (n, (p, r, g), gap) in rest {
                div { key: "{p}", class: if p == me { "prow rung me" } else { "prow rung" },
                    Bg { k: backend::banner(&st, &p) }
                    span { class: "rank", "{n}" }
                    button { class: "who", onclick: move |_| c.go(Screen::Player(p)),
                        Who { p, size: 46 }
                        span { class: "grow", span { class: "nm", "{st.name(&p)}" }
                            span { class: "sub", "{fmt::tier(r, g)}" }
                        }
                    }
                    game::Form { recent: game::stats(&st, &me, &p, Some(kind())).recent }
                    span { class: "rung-e", b { class: "num", "{r}" } small { if gap == 0 { "Bằng điểm hạng trên" } else { "Kém hạng trên {gap}" } } }
                }
            }
            if !bench.is_empty() {
                div { class: "bench",
                    span { "Chưa đánh trận {word} xếp hạng nào" }
                    for p in bench { button { key: "{p}", class: "bench-p", onclick: move |_| c.go(Screen::Player(p)), Who { p, size: 30 } "{st.name(&p)}" } }
                }
            }
        }
        }
        div { fun::ChaseCard { kind: kind() } SeasonBoard { kind: kind() } }
        }
        h2 { "Các bậc hạng" }
        div { class: "tiers",
            for (i, t) in game::TIERS.iter().enumerate() {
                div { key: "{i}", class: if my_ix == Some(i) { "tier on" } else if soon == Some(i) { "tier soon" } else { "tier" },
                    TierBadge { ix: Some(i), size: 96 }
                    b { "{t.name}" }
                    span { class: "muted num", if i == 0 { "dưới {rules.tiers[1].min_rating}" } else { "{rules.tiers[i].min_rating}" } }
                    if my_ix == Some(i) { small { "Bạn ở đây" } } else if soon == Some(i) { small { "Tạm tính" } }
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
    let cloud_txt = crate::cloud::label(peers).1;
    let devices: Vec<(String, bool)> = st
        .accounts
        .get(&me)
        .map(|a| a.devices.iter().map(|(d, i)| (format!("{} ({})", i.label, &d.to_hex()[..6]), i.revoked_at.is_some())).collect())
        .unwrap_or_default();
    rsx! {
        div { class: "cols three me",
        div {
        PlayerHero { p: me }
        button { class: "primary big", onclick: move |_| share_player(c, me), Ic { n: "share" } "Khoe thẻ của bạn" }
        }
        div { SkillCard { p: me } }
        div { EloPanel { p: me }
            if st.ledger(&me, Kind::Singles).is_empty() || st.ledger(&me, Kind::Doubles).is_empty() {
                {
                    let k = if st.ledger(&me, Kind::Singles).is_empty() { Kind::Singles } else { Kind::Doubles };
                    rsx! {
                        button { class: "lane first", onclick: move |_| enter(c, (k, true)),
                            Bg { k: if k == Kind::Singles { "smash" } else { "shida" }, clip: true }
                            b { "Mở đường ELO {fmt::kind(k).to_lowercase()}" }
                            span { "Đánh một trận xếp hạng là có điểm đầu tiên." }
                            i { class: "go", Ic { n: "play" } }
                        }
                    }
                }
            }
        }
        }
        MedalShelf { p: me }
        div { class: "cols",
        section {
        h2 { "Thẻ của bạn" }
        fun::FrameShelf {}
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
        }
        section { class: "settings",
        h2 { "Cài đặt" }
        div { class: "card", fun::SoundToggles { motion: true } }
        details { class: "card list",
            summary { Ic { n: "device" } "Thiết bị của tài khoản" }
            for (d, revoked) in devices {
                div { class: "item", key: "{d}", span { class: "grow", "{d}" } if revoked { span { class: "pill bad", "đã thu hồi" } } }
            }
            p { class: "muted small", "Dùng cùng tài khoản trên máy khác (ví dụ laptop làm trạm phân tích): chọn “Khôi phục” và nhập 12 từ (hoặc “Đăng nhập” nếu là tài khoản nhóm)." }
        }
        details { class: "card small",
            summary { Ic { n: "sync" } "Đồng bộ" }
            p { class: "muted", "{cloud_txt}" }
            for l in crate::cloud::lines() { div { key: "{l}", class: "muted", "{l}" } }
            p { if WEB { "Đang nối thẳng với {peers} máy" } else { "Đang mở cổng {port} · thấy {peers} máy quanh đây" } }
            for (i, l) in log.into_iter().enumerate() { div { key: "{i}", class: "muted", "{l}" } }
            if !WEB { button { onclick: move |_| { net::kick(); c.say("Đang đồng bộ…") }, "Đồng bộ ngay" } }
        }
        if crate::cloud::status().on {
            details { class: "card", summary { Ic { n: "link" } "Nối thẳng hai máy" } p { class: "muted small", "Dùng để chuyển ảnh, hoặc đồng bộ với người ngoài nhóm." } Nearby {} }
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
