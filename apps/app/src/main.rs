//! App Badminton AI — giao diện (Dioxus). Chạy trên máy tính, Android, iOS.
//! Thiết kế: docs/LOCAL_FIRST.md. Dữ liệu ở máy, tự đồng bộ (đã mã hoá) qua trạm công cộng, hoặc nối thẳng trong WiFi.

mod analysis;
mod backend;
mod card;
mod cloud;
mod fun;
mod game;
#[cfg_attr(target_arch = "wasm32", path = "net_web.rs")]
mod net;
#[cfg_attr(target_arch = "wasm32", path = "ui_connect_web.rs")]
mod ui_connect;
mod ui_match;
mod ui_social;
mod ui_feed;

use badminton_core::state::State;
use dioxus::prelude::*;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

/// Tắt chuyển động: theo lựa chọn trong Hồ sơ, chưa chọn thì theo cài đặt của máy.
pub static STILL: GlobalSignal<bool> = Signal::global(|| false);

/// Bản chạy trong trình duyệt (thêm vào màn hình chính, không cần cài).
pub const WEB: bool = cfg!(target_arch = "wasm32");

pub async fn sleep(d: Duration) {
    #[cfg(target_arch = "wasm32")]
    gloo_timers::future::sleep(d).await;
    #[cfg(not(target_arch = "wasm32"))]
    tokio::time::sleep(d).await;
}

#[derive(Debug, Clone, PartialEq)]
pub enum Screen {
    Feed,
    Friends,
    NewMatch,
    Ranking,
    Profile,
    Match(String),
    Player(badminton_core::AccountId),
}

#[derive(Clone, Copy)]
pub struct Ctx {
    pub st: Signal<Rc<State>>,
    pub screen: Signal<Screen>,
    /// (số lượt, câu đang hiện): lượt để giờ tắt của câu cũ không tắt nhầm câu mới.
    pub toast: Signal<Option<(u32, String)>>,
    pub tick: Signal<u64>,
    /// Ảnh thẻ khoe đang xem trước.
    pub share: Signal<Option<String>>,
}

impl Ctx {
    pub fn refresh(mut self) {
        self.st.set(Rc::new(backend::build_state()));
    }
    pub fn say(mut self, msg: impl Into<String>) {
        static TURN: AtomicU32 = AtomicU32::new(0);
        let msg = msg.into();
        // Câu đang hiện thì để yên, không cho nháy lại.
        if self.toast.peek().as_ref().is_none_or(|t| t.1 != msg) {
            self.toast.set(Some((TURN.fetch_add(1, Ordering::Relaxed), msg)));
        }
    }
    /// Sang màn khác, về đầu trang. Trên web ghi vào lịch sử để nút (hoặc cử chỉ) quay lại của máy dùng được.
    pub fn go(mut self, s: Screen) {
        let mut js = "scrollTo(0,0);".to_string();
        if WEB && *self.screen.peek() != s {
            let (list, at) = &mut *TRAIL.write();
            list.truncate(*at + 1);
            list.push(s.clone());
            *at = list.len() - 1;
            js = format!("history.replaceState({{...history.state,y:scrollY}},'');history.pushState({{n:{at}}},'');{js}");
        }
        self.screen.set(s);
        // Nút vừa bấm có thể đã biến mất cùng màn cũ: đưa bàn phím và máy đọc màn hình vào màn mới.
        document::eval(&format!("{js}setTimeout(()=>{{if(document.activeElement===document.body)document.querySelector('.content')?.focus({{preventScroll:true}})}},80)"));
    }
    /// Phát một sự kiện của mình rồi vẽ lại.
    pub fn act(self, body: badminton_core::Body) -> bool {
        match backend::emit(body) {
            Ok(_) => {
                self.refresh();
                true
            }
            Err(e) => {
                self.say(format!("{e:#}"));
                false
            }
        }
    }
}

pub fn ctx() -> Ctx {
    use_context::<Ctx>()
}

/// Các màn đã qua và vị trí hiện tại, song song với lịch sử của trình duyệt (chỉ bản web).
static TRAIL: GlobalSignal<(Vec<Screen>, usize)> = Signal::global(|| (vec![Screen::Feed], 0));

/// Nghe nút quay lại của máy. Đang bấm điểm thì giữ nguyên màn: vuốt nhầm ở mép không được làm mất bảng điểm.
async fn follow_back(mut c: Ctx) {
    let mut js = document::eval(
        "history.scrollRestoration='manual';history.replaceState({n:0},'');addEventListener('popstate',e=>dioxus.send([e.state?.n??0,e.state?.y??0]));await new Promise(()=>{})",
    );
    while let Ok((n, y)) = js.recv::<(usize, f64)>().await {
        let sheet = c.share.peek().is_some();
        if sheet || hold(c) == "play" {
            let at = TRAIL.peek().1;
            if n != at {
                c.share.set(None);
                document::eval(&format!("history.go({})", at as i64 - n as i64));
                if !sheet { c.say("Đang bấm điểm. Bấm “Sảnh” nếu muốn rời bảng điểm.") }
            }
            continue;
        }
        let Some(s) = TRAIL.peek().0.get(n).cloned() else { continue };
        TRAIL.write().1 = n;
        c.screen.set(s);
        document::eval(&format!("requestAnimationFrame(()=>requestAnimationFrame(()=>scrollTo(0,{y})))"));
    }
}

/// Người dùng đang làm dở việc gì, để bản web biết lúc nào được đổi sang bản mới (web/index.html đọc `data-hold`).
/// "play" = đang bấm điểm: không bao giờ tải lại trang. "busy" = chỉ đổi khi người dùng bấm nút. "" = đổi được.
fn hold(c: Ctx) -> &'static str {
    use badminton_core::{event::Mode, state::Phase};
    let Some(me) = backend::identity().map(|i| i.account()) else { return "" };
    let (st, screen) = ((c.st)(), (c.screen)());
    let live = |id: &str| st.matches.get(id).is_some_and(|m| m.owner == me && m.phase == Phase::Playing && m.mode == Mode::Referee);
    let recent = |ms: u64| backend::now_ms().saturating_sub(ms) < 6 * 3_600_000;
    match &screen {
        Screen::Match(id) if live(id) => "play",
        _ if (c.share)().is_some() || st.matches.iter().any(|(id, m)| live(id) && recent(m.created_ms)) => "busy",
        Screen::Feed | Screen::Ranking | Screen::Player(_) => "",
        Screen::Match(id) if st.matches.get(id).is_none_or(|m| matches!(m.phase, Phase::Settled | Phase::Confirmed | Phase::Cancelled)) => "",
        Screen::Friends if cloud::status().on => "",
        _ => "busy",
    }
}

#[cfg(target_arch = "wasm32")]
fn main() {
    std::panic::set_hook(Box::new(|info| {
        let msg = info.to_string();
        web_sys::console::error_1(&msg.as_str().into());
        if let Some(w) = web_sys::window() {
            let _ = w.alert_with_message(&format!("App gặp lỗi. Dữ liệu đã lưu vẫn còn, hãy tắt hẳn app rồi mở lại.\n\n{msg}"));
        }
    }));
    wasm_bindgen_futures::spawn_local(async {
        match backend::init_web().await {
            Ok(()) => dioxus::launch(App),
            Err(e) => {
                let body = web_sys::window().and_then(|w| w.document()).and_then(|d| d.body());
                if let Some(b) = body {
                    b.set_text_content(Some(&format!("Không mở được dữ liệu: {e:#}. Hãy tắt chế độ duyệt riêng tư rồi mở lại.")));
                }
            }
        }
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    if let Err(e) = backend::init() {
        eprintln!("Không mở được dữ liệu: {e:#}");
        std::process::exit(1);
    }
    if backend::identity().is_some() {
        net::start();
    }
    #[cfg(feature = "desktop")]
    {
        use dioxus::desktop::{Config, LogicalSize, WindowBuilder};
        let cfg = Config::new()
            .with_window(
                WindowBuilder::new()
                    .with_title("Badminton AI")
                    .with_inner_size(LogicalSize::new(1280.0, 860.0)),
            )
            .with_data_directory(backend::data_dir().join("webview"))
            .with_menu(None);
        dioxus::LaunchBuilder::desktop().with_cfg(cfg).launch(App);
    }
    #[cfg(not(feature = "desktop"))]
    dioxus::launch(App);
}

#[component]
fn App() -> Element {
    let st = use_signal(|| Rc::new(backend::build_state()));
    let screen = use_signal(|| Screen::Feed);
    let toast = use_signal(|| None);
    let tick = use_signal(|| 0u64);
    let share = use_signal(|| None::<String>);
    let c = use_context_provider(|| Ctx { st, screen, toast, tick, share });
    let has_account = use_signal(|| backend::identity().is_some());

    // Theo dõi thay đổi từ luồng mạng / phân tích để vẽ lại.
    use_future(move || async move {
        let mut last = backend::CHANGED.load(Ordering::SeqCst);
        let mut tick = c.tick;
        loop {
            sleep(Duration::from_millis(600)).await;
            let now = backend::CHANGED.load(Ordering::SeqCst);
            if now != last {
                last = now;
                c.refresh();
            }
            tick += 1;
            #[cfg(target_arch = "wasm32")]
            if let Some(e) = store::Store::write_error() {
                c.say(format!("KHÔNG lưu được dữ liệu vào máy: {e}"));
            }
        }
    });
    use_effect(move || {
        document::eval(include_str!("fx.js"));
        if WEB {
            spawn(follow_back(c));
            spawn(async move {
                if document::eval("const n=sessionStorage.bmNew;delete sessionStorage.bmNew;return !!n").await.is_ok_and(|v| v.as_bool() == Some(true)) {
                    c.say("Đã lên bản mới");
                }
            });
        }
        spawn(async {
            *STILL.write() = match backend::store().kv_get("fx_motion").ok().flatten().as_deref() {
                Some(v) => v == "0",
                None => document::eval("return matchMedia('(prefers-reduced-motion: reduce)').matches").await.is_ok_and(|v| v.as_bool() == Some(true)),
            };
        });
    });
    // Vừa tạo xong tài khoản còn màn 12 từ khôi phục: cũng là đang dở.
    let hold = if has_account() { hold(c) } else if { let _ = st(); backend::identity().is_some() } { "busy" } else { "" };

    rsx! {
        style { {game::CSS.as_str()} }
        div { class: if STILL() { "app still" } else { "app" }, "data-hold": hold,
            div { class: "beams", "aria-hidden": "true", i {} i {} i {} game::CourtArt {} }
            if !has_account() {
                ui_social::Onboarding { done: has_account }
            } else {
                TopBar {}
                TabBar {}
                // Danh sách một phần tử, để khoá theo màn: đổi màn là dựng lại nên hiệu ứng vào chạy lại.
                for s in [screen()] {
                    div { key: "{s:?}", class: "content", role: "main", tabindex: "-1",
                        match s {
                            Screen::Feed => rsx! { ui_feed::Feed {} },
                            Screen::Friends => rsx! { ui_social::Friends {} },
                            Screen::NewMatch => rsx! { ui_social::NewMatch {} },
                            Screen::Ranking => rsx! { ui_social::Ranking {} },
                            Screen::Profile => rsx! { ui_social::Profile {} },
                            Screen::Player(p) => rsx! { ui_social::PlayerPage { p } },
                            Screen::Match(id) => rsx! { ui_match::MatchPage { mid: id } },
                        }
                    }
                }
                fun::LevelUp {}
                fun::ShareSheet {}
            }
            // Để ngoài khối trên: khối đó dựng lại từ đầu mỗi lần đổi màn (khoá theo `screen`).
            if has_account() { cloud::Cloud {} }
            Toast {}
        }
    }
}

/// Thông báo ngắn, câu dài thì để lâu hơn. Vùng chứa luôn có mặt để máy đọc màn hình nghe được câu mới.
#[component]
fn Toast() -> Element {
    let mut toast = ctx().toast;
    let secs = |t: &str| (2.0 + t.chars().count() as f32 * 0.055).clamp(4.0, 10.0);
    use_effect(move || {
        let Some((n, t)) = toast() else { return };
        spawn(async move {
            sleep(Duration::from_millis((secs(&t) * 1000.0) as u64 + 250)).await;
            if toast.peek().as_ref().is_some_and(|x| x.0 == n) { toast.set(None) }
        });
    });
    rsx! {
        div { class: "toasts", role: "status",
            for (n, t) in toast() {
                div { key: "{n}", class: "toast", style: "--stay:{secs(&t)}s", onclick: move |_| toast.set(None), "{t}" }
            }
        }
    }
}

/// Đầu trang: tên app, icon đồng bộ, và (màn rộng) thẻ của mình. Menu nằm chung hàng này khi màn rộng.
#[component]
fn TopBar() -> Element {
    let c = ctx();
    let st = (c.st)();
    let Some(me) = backend::identity().map(|i| i.account()) else { return rsx! {} };
    let h = st.head(&me, scoring::Kind::Singles, &rating::Ruleset::v1());
    rsx! {
        header { class: "topbar",
            button { class: "brand", "aria-label": "Badminton AI, về sảnh", onclick: move |_| c.go(Screen::Feed), card::Art { k: "shuttle" } span { "Badminton" b { "AI" } } }
            span { class: "grow" }
            if WEB {
                button { class: "newbtn", title: "Có bản mới, bấm để cập nhật", "aria-label": "Có bản mới, bấm để cập nhật", onclick: |_| { document::eval("window.bmUpdate?.()"); }, game::Ic { n: "update" } "Bản mới" }
            }
            SyncIcon {}
            button { class: "mechip", onclick: move |_| c.go(Screen::Profile), game::Who { p: me, size: 38 } span { b { "{st.name(&me)}" } small { "{h.rating} ELO" } } }
        }
    }
}

/// Icon đồng bộ ở góc: xanh = xong, xoay = đang gửi/nối, gạch chéo = mất mạng. Bấm để xem chữ.
#[component]
fn SyncIcon() -> Element {
    let c = ctx();
    let _ = (c.tick)();
    let me = backend::identity().map(|i| i.account().to_hex()).unwrap_or_default();
    let peers = net::shared().peers.values().filter(|p| p.last_seen.elapsed().as_secs() < net::ALIVE_S && p.account != me).count();
    let (cls, text) = cloud::label(peers);
    let say = text.clone();
    let icon = if cls == "off" { "cloudoff" } else { "sync" };
    rsx! {
        button { class: "syncbtn {cls}", title: "{text}", "aria-label": "Đồng bộ: {text}",
            onclick: move |_| {
                    net::kick();
                    if cloud::status().on { c.say(say.clone()) } else { c.go(Screen::Friends) }
            },
            game::Ic { n: icon }
            i {}
        }
    }
}

#[component]
fn TabBar() -> Element {
    let c = ctx();
    let cur = (c.screen)();
    let st = (c.st)();
    let me = backend::identity().map(|i| i.account());
    let requests = me.map(|m| st.incoming_requests(&m).len()).unwrap_or(0);
    let tab = |s: Screen, icon: &'static str, label: &'static str, badge: usize| {
        let active = match &cur {
            Screen::Match(_) => s == Screen::Feed,
            Screen::Player(_) => s == Screen::Friends,
            x => *x == s,
        };
        let play = s == Screen::NewMatch;
        rsx! {
            button { class: if active { "tab active" } else { "tab" }, class: if play { "tabplay" }, "aria-current": if active { "page" }, onclick: move |_| c.go(s.clone()),
                span { class: "ti", game::Ic { n: icon } }
                span { class: "tl", "{label}" }
                if badge > 0 { span { class: "dot", "aria-label": "{badge} lời mời", "{badge}" } }
            }
        }
    };
    rsx! {
        nav { class: "tabbar", "aria-label": "Menu chính",
            {tab(Screen::Feed, "home", "Sảnh", 0)}
            {tab(Screen::Friends, "friends", "Bạn bè", requests)}
            {tab(Screen::NewMatch, "play", "Đấu", 0)}
            {tab(Screen::Ranking, "trophy", "Xếp hạng", 0)}
            {tab(Screen::Profile, "user", "Hồ sơ", 0)}
        }
    }
}

/// Tiện ích dùng chung cho giao diện.
pub mod fmt {
    use badminton_core::state::{Match, Phase, State};
    use badminton_core::AccountId;
    use scoring::Kind;

    pub fn phase(m: &Match) -> (&'static str, &'static str) {
        match m.phase {
            Phase::NeedTeams => ("Chờ xếp đội", "warn"),
            Phase::Ready => ("Sẵn sàng thi đấu", "info"),
            Phase::Playing => ("Đang thi đấu", "live"),
            Phase::Disputed => ("Báo sai tỷ số", "bad"),
            Phase::Settled => ("Đã tính ELO", "ok"),
            Phase::Confirmed => ("Đã kết thúc", "ok"),
            Phase::Cancelled => ("Đã huỷ", "muted"),
        }
    }

    pub fn kind(k: Kind) -> &'static str {
        match k {
            Kind::Singles => "Đơn",
            Kind::Doubles => "Đôi",
        }
    }

    pub fn names(st: &State, ids: &[AccountId]) -> String {
        ids.iter().map(|p| st.name(p)).collect::<Vec<_>>().join(" & ")
    }

    pub fn score(m: &Match) -> String {
        m.result
            .as_ref()
            .map(|r| r.games.iter().map(|(a, b)| format!("{a}-{b}")).collect::<Vec<_>>().join("  "))
            .unwrap_or_default()
    }

    pub fn ago(ms: u64) -> String {
        let now = crate::backend::now_ms();
        let s = now.saturating_sub(ms) / 1000;
        match s {
            0..=59 => "vừa xong".into(),
            60..=3599 => format!("{} phút trước", s / 60),
            3600..=86399 => format!("{} giờ trước", s / 3600),
            _ => format!("{} ngày trước", s / 86400),
        }
    }

    pub fn tier(r: i32, games: u32) -> String {
        let rules = rating::Ruleset::v1();
        match rules.tier(r, games) {
            Some(_) => crate::game::TIERS[crate::game::tier_ix(r, games).unwrap_or(0)].name.into(),
            None => format!("Phân hạng {games}/{}", rules.provisional_games),
        }
    }
}
