//! Tài khoản, bạn bè, tạo trận, xếp hạng, hồ sơ — LOCAL_FIRST mục 10.

use crate::{Screen, backend, ctx, fmt, net};
use badminton_core::event::{Body, Mode, new_match_id};
use badminton_core::identity::{AccountId, display_name};
use badminton_core::state::FriendStatus;
use dioxus::prelude::*;
use scoring::{Format, Kind};

const AVATARS: [&str; 12] = ["🏸", "🦅", "🐯", "🦊", "🐼", "🐉", "⚡", "🔥", "🌊", "🍀", "⭐", "🎯"];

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
                h1 { "🔐 Mã khôi phục" }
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
            h1 { "🏸 Badminton AI" }
            p { class: "muted", "Ghi trận, leo hạng ELO cùng bạn bè. Không cần server: dữ liệu nằm trên máy bạn và tự đồng bộ khi gặp bạn bè cùng WiFi." }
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
                div { class: "emoji-row",
                    for a in AVATARS {
                        button { key: "{a}", class: if avatar() == a { "on" } else { "" }, onclick: move |_| avatar.set(a.to_string()), "{a}" }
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

#[component]
pub fn Friends() -> Element {
    let c = ctx();
    let st = (c.st)();
    let _ = (c.tick)();
    let Some(me) = backend::identity().map(|i| i.account()) else { return rsx! {} };
    let incoming = st.incoming_requests(&me);
    let friends = st.friends_of(&me);
    let (port, nearby, err) = {
        let s = net::shared();
        let mut seen = std::collections::BTreeMap::new();
        for p in s.peers.values() {
            if p.last_seen.elapsed().as_secs() < 15 && p.account != me.to_hex() {
                seen.insert(p.account.clone(), p.name.clone());
            }
        }
        (s.port, seen.into_iter().collect::<Vec<_>>(), s.error.clone())
    };
    let mut manual = use_signal(String::new);
    rsx! {
        h1 { "Bạn bè" }
        div { class: "card",
            div { class: "row",
                span { class: "avatar", "{st.avatar(&me)}" }
                div {
                    b { "{st.display(&me)}" }
                    div { class: "muted small", "Đây là tên của bạn. Người khác thấy bạn trong mục “Quanh đây” khi cùng WiFi." }
                }
            }
        }
        if !incoming.is_empty() {
            h2 { "Lời mời kết bạn" }
            div { class: "card list",
                for p in incoming {
                    div { class: "item", key: "{p}",
                        span { class: "avatar", "{st.avatar(&p)}" }
                        b { class: "grow", "{st.display(&p)}" }
                        button { class: "primary", onclick: move |_| { if c.act(Body::FriendAccepted { from: p }) { c.say("Đã thành bạn bè") } }, "Đồng ý" }
                        button { onclick: move |_| { c.act(Body::FriendDeclined { from: p }); }, "✕" }
                    }
                }
            }
        }
        h2 { "📡 Người chơi quanh đây (cùng WiFi)" }
        div { class: "card list",
            if let Some(e) = err { p { class: "small", style: "color:var(--bad)", "{e}" } }
            if nearby.is_empty() {
                p { class: "muted small", "Chưa thấy ai. Hai máy cần mở app và cùng một mạng WiFi. Lần đầu điện thoại có thể hỏi quyền “Mạng cục bộ” — hãy cho phép." }
            }
            for (acc_hex, name) in nearby {
                {
                    let acc = AccountId::from_hex(&acc_hex);
                    let status = acc.map(|a| st.friend_status(&me, &a)).unwrap_or(FriendStatus::None);
                    rsx! {
                        div { class: "item", key: "{acc_hex}",
                            span { class: "avatar", "{acc.map(|a| st.avatar(&a)).unwrap_or_default()}" }
                            b { class: "grow", "{name}" }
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
        h2 { "Bạn bè ({friends.len()})" }
        div { class: "card list",
            if friends.is_empty() { p { class: "muted small", "Chưa có bạn bè. Lần đầu kết bạn cần ở gần nhau, cùng WiFi." } }
            for f in friends {
                {
                    let h = st.head(&f, Kind::Singles, &rating::Ruleset::v1());
                    let hd = st.head(&f, Kind::Doubles, &rating::Ruleset::v1());
                    rsx! {
                        div { class: "item", key: "{f}",
                            span { class: "avatar", "{st.avatar(&f)}" }
                            div { class: "grow",
                                b { "{st.display(&f)}" }
                                div { class: "muted small", "Đơn {h.rating} · Đôi {hd.rating}" }
                            }
                            button { class: "ghost small", onclick: move |_| { c.act(Body::Unfriended { other: f }); }, "Huỷ kết bạn" }
                        }
                    }
                }
            }
        }
        details { class: "card",
            summary { class: "muted small", "Không thấy nhau? Kết nối bằng địa chỉ IP" }
            p { class: "small muted", "Máy này đang nghe ở cổng {port}. Trên máy kia nhập IP:cổng của máy này (xem IP trong cài đặt WiFi)." }
            div { class: "row",
                input { value: "{manual}", placeholder: "192.168.1.10:51234", oninput: move |e| manual.set(e.value()) }
                button { onclick: move |_| {
                    match manual().trim().parse() {
                        Ok(a) => { net::add_manual(a); c.say("Đang kết nối…") }
                        Err(_) => c.say("Địa chỉ phải có dạng IP:cổng"),
                    }
                }, "Kết nối" }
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
    rsx! {
        h1 { "Tạo trận" }
        div { class: "card",
            label { "Loại trận" }
            div { class: "seg",
                button { class: if kind() == Kind::Singles { "on" } else { "" }, onclick: move |_| { kind.set(Kind::Singles); picked.set(vec![]) }, "Đơn" }
                button { class: if kind() == Kind::Doubles { "on" } else { "" }, onclick: move |_| { kind.set(Kind::Doubles); picked.set(vec![]) }, "Đôi" }
            }
            label { "Tính điểm" }
            div { class: "seg",
                button { class: if ranked() { "on" } else { "" }, onclick: move |_| ranked.set(true), "🏆 Xếp hạng (tính ELO)" }
                button { class: if !ranked() { "on" } else { "" }, onclick: move |_| ranked.set(false), "🤝 Giao hữu" }
            }
            label { "Chế độ" }
            div { class: "seg",
                button { class: if mode() == Mode::Referee { "on" } else { "" }, onclick: move |_| mode.set(Mode::Referee), "🧑‍⚖️ Tự bấm điểm" }
                button { class: if mode() == Mode::AutoRecord { "on" } else { "" }, onclick: move |_| mode.set(Mode::AutoRecord), "🎥 Quay video" }
            }
            p { class: "muted small",
                if mode() == Mode::Referee { "Một người làm trọng tài bấm điểm từng pha, app tự tính luật BWF. Không có video — nhẹ và nhanh nhất. Sau trận vẫn thêm video được." }
                else { "Quay cả trận rồi nhập tỷ số. Video lưu trong máy, KHÔNG tự phân tích — chỉ phân tích khi bạn bấm." }
            }
            label { "Bạn" }
            div { class: "seg",
                button { class: if owner_plays() { "on" } else { "" }, onclick: move |_| { owner_plays.set(true); picked.set(vec![]) }, "Cùng chơi" }
                button { class: if !owner_plays() { "on" } else { "" }, onclick: move |_| { owner_plays.set(false); picked.set(vec![]) }, "Chỉ làm trọng tài" }
            }
        }
        h2 { "Mời bạn bè ({picked().len()}/{need})" }
        div { class: "card list",
            if friends.is_empty() {
                p { class: "muted small", "Bạn chưa có bạn bè. Chỉ mời được người trong danh sách bạn bè (kết bạn ở tab Bạn bè)." }
            }
            for f in friends {
                {
                    let on = picked().contains(&f);
                    rsx! {
                        div { class: "item", key: "{f}",
                            span { class: "avatar", "{st.avatar(&f)}" }
                            b { class: "grow", "{st.display(&f)}" }
                            button {
                                class: if on { "primary" } else { "" },
                                disabled: !on && picked().len() >= need,
                                onclick: move |_| {
                                    let mut v = picked();
                                    if let Some(i) = v.iter().position(|x| *x == f) { v.remove(i); } else { v.push(f); }
                                    picked.set(v);
                                },
                                if on { "✓ Đã chọn" } else { "Mời" }
                            }
                        }
                    }
                }
            }
        }
        button {
            class: "primary big",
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
                    c.say("Đã tạo phòng chờ — chờ mọi người bấm Tham gia trên máy của họ");
                    c.go(Screen::Match(mid));
                }
            },
            "Tạo phòng chờ"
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
    rsx! {
        h1 { "Xếp hạng bạn bè" }
        div { class: "seg",
            button { class: if kind() == Kind::Singles { "on" } else { "" }, onclick: move |_| kind.set(Kind::Singles), "Đánh đơn" }
            button { class: if kind() == Kind::Doubles { "on" } else { "" }, onclick: move |_| kind.set(Kind::Doubles), "Đánh đôi" }
        }
        div { class: "card",
            table {
                thead { tr { th { "#" } th { "Người chơi" } th { "ELO" } th { "Hạng" } } }
                tbody {
                    for (i, (p, r, g)) in board.into_iter().enumerate() {
                        tr { key: "{p}", style: if p == me { "background:#22c55e14" } else { "" },
                            td { class: if i < 3 { "rank top" } else { "rank" }, "{i + 1}" }
                            td { "{st.avatar(&p)} {st.display(&p)}" }
                            td { b { "{r}" } }
                            td { class: "small", "{fmt::tier(r, g)}" }
                        }
                    }
                }
            }
        }
        p { class: "muted small", "Chỉ trận Xếp hạng được tất cả người chơi xác nhận mới tính ELO. 10 trận đầu là giai đoạn xếp hạng (điểm thay đổi nhanh hơn). Bảng chỉ gồm bạn bè — điểm của người chưa gặp lại cùng WiFi có thể chưa mới nhất." }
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
    let mut show_phrase = use_signal(|| false);
    let rules = rating::Ruleset::v1();
    let (port, log, peers) = {
        let s = net::shared();
        (s.port, s.log.iter().take(8).cloned().collect::<Vec<_>>(), s.peers.values().filter(|p| p.last_seen.elapsed().as_secs() < 15).count())
    };
    let devices: Vec<(String, bool)> = st
        .accounts
        .get(&me)
        .map(|a| a.devices.iter().map(|(d, i)| (format!("{} ({})", i.label, &d.to_hex()[..6]), i.revoked_at.is_some())).collect())
        .unwrap_or_default();
    rsx! {
        h1 { "Tôi" }
        div { class: "card",
            div { class: "row",
                span { class: "avatar", "{avatar}" }
                b { "{display_name(&name(), &me)}" }
                if backend::is_admin(&me) { span { class: "pill info", "👑 Admin" } }
            }
            label { "Tên hiển thị" }
            input { value: "{name}", maxlength: "24", oninput: move |e| name.set(e.value()) }
            label { "Ảnh đại diện" }
            div { class: "emoji-row",
                for a in AVATARS {
                    button { key: "{a}", class: if avatar() == a { "on" } else { "" }, onclick: move |_| avatar.set(a.to_string()), "{a}" }
                }
            }
            button { class: "big", onclick: move |_| { if c.act(Body::ProfileUpdated { name: name(), avatar: avatar() }) { c.say("Đã lưu hồ sơ") } }, "Lưu hồ sơ" }
            p { class: "muted small", "Đổi tên không đổi ID: lịch sử, ELO và bạn bè vẫn giữ nguyên." }
        }
        for (k, title) in [(Kind::Singles, "Sổ ELO đánh đơn"), (Kind::Doubles, "Sổ ELO đánh đôi")] {
            {
                let h = st.head(&me, k, &rules);
                let links = st.ledger(&me, k).to_vec();
                rsx! {
                    h2 { "{title}: {h.rating} · {fmt::tier(h.rating, h.games)}" }
                    div { class: "card",
                        if links.is_empty() { p { class: "muted small", "Chưa có trận xếp hạng nào. Điểm khởi đầu {rules.initial}." } }
                        for l in links.iter().rev().take(10) {
                            div { class: "row spread small", key: "{l.match_id}", style: "padding:4px 0",
                                span { class: "muted", "Trận {l.games_after}" }
                                span { "{l.before} → {l.after}" }
                                span { class: if l.delta >= 0 { "elo-up" } else { "elo-down" }, if l.delta >= 0 { "+{l.delta}" } else { "{l.delta}" } }
                            }
                        }
                    }
                }
            }
        }
        h2 { "Thiết bị của tài khoản" }
        div { class: "card list",
            for (d, revoked) in devices {
                div { class: "item", key: "{d}", span { class: "grow", "{d}" } if revoked { span { class: "pill bad", "đã thu hồi" } } }
            }
            p { class: "muted small", "Dùng cùng tài khoản trên máy khác (ví dụ laptop làm trạm phân tích): chọn “Khôi phục” và nhập 12 từ." }
        }
        h2 { "Đồng bộ" }
        div { class: "card small",
            p { "Đang mở cổng {port} · thấy {peers} máy quanh đây" }
            for (i, l) in log.into_iter().enumerate() { div { key: "{i}", class: "muted", "{l}" } }
            button { onclick: move |_| { net::kick(); c.say("Đang đồng bộ…") }, "🔄 Đồng bộ ngay" }
        }
        h2 { "Bảo mật" }
        div { class: "card",
            if show_phrase() {
                div { class: "phrase",
                    for (i, w) in backend::store().recovery_phrase().ok().flatten().unwrap_or_default().split_whitespace().enumerate() {
                        span { key: "{i}", "{i + 1}. {w}" }
                    }
                }
                button { onclick: move |_| show_phrase.set(false), "Ẩn" }
            } else {
                p { class: "muted small", "12 từ khôi phục là chìa khoá duy nhất của tài khoản. Đừng cho ai xem." }
                button { onclick: move |_| show_phrase.set(true), "🔐 Xem 12 từ khôi phục" }
            }
        }
        p { class: "muted small", "Dữ liệu: {backend::data_dir().display()}" }
    }
}
