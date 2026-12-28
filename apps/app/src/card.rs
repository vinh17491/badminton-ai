//! Thẻ người chơi (D21): ảnh nền vận động viên, chỉ số vòng tròn, thẻ sưu tầm.
//! Ảnh lấy từ Wikimedia Commons, có giấy phép dùng lại; nguồn ở `assets/photos/CREDITS.md` và màn Hồ sơ.

use crate::game::{self, Form, Ic, TierBadge, Who, stats, tier_ix, tier_progress};
use crate::{Screen, backend, ctx, fmt};
use badminton_core::AccountId;
use badminton_core::state::State;
use dioxus::prelude::*;
use scoring::{Kind, Scoreboard, Setup, Team};

pub struct Photo {
    pub key: &'static str,
    pub name: &'static str,
    /// (tác giả, giấy phép, trang gốc)
    pub credit: (&'static str, &'static str, &'static str),
    /// Tiêu điểm (khuôn mặt) theo % để cắt dải hẹp vẫn thấy mặt.
    focus: (u8, u8),
    /// Màu nhấn của người dùng ảnh này, đủ đậm trên nền trắng.
    pub accent: &'static str,
    #[cfg(not(target_arch = "wasm32"))]
    bytes: &'static [u8],
}

macro_rules! photo {
    ($key:literal, $name:literal, $by:literal, $lic:literal, $page:literal, $x:literal, $y:literal, $accent:literal) => {
        Photo {
            key: $key,
            name: $name,
            credit: ($by, $lic, concat!("https://commons.wikimedia.org/wiki/File:", $page)),
            focus: ($x, $y),
            accent: $accent,
            #[cfg(not(target_arch = "wasm32"))]
            bytes: include_bytes!(concat!("../assets/photos/", $key, ".webp")),
        }
    };
}

pub static PHOTOS: [Photo; 11] = [
    photo!("lindan", "Lin Dan", "Antony Stanley", "CC BY-SA 2.0", "Point_Won_(7758865282).jpg", 52, 16, "#d3221c"),
    photo!("leechongwei", "Lee Chong Wei", "Antony Stanley", "CC BY-SA 2.0", "Lee_Chong_Wei_Prepares_To_Smash.jpg", 42, 34, "#b97800"),
    photo!("shida", "Chiharu Shida", "Hiroki.loh.st", "CC BY-SA 4.0", "ShidaC_PMO2026.jpg", 50, 38, "#d81e5b"),
    photo!("axelsen", "Viktor Axelsen", "Fauziananta", "CC BY 4.0", "Viktor_Axelsen_-_Indonesia_Masters_2018.jpg", 45, 14, "#a81b32"),
    photo!("momota", "Kento Momota", "Nardisoero", "CC BY-SA 4.0", "Kento_Momota_(JPN).jpg", 55, 22, "#1455d9"),
    photo!("tienminh", "Nguyễn Tiến Minh", "Hvshopcaulong", "CC BY-SA 4.0", "Nguyen_Tien_Minh_Viet_Nam.jpg", 38, 14, "#0a7fb0"),
    photo!("yamaguchi", "Akane Yamaguchi", "Jurnal Bulutangkis", "CC BY 3.0", "Akane_Yamaguchi_Indonesia_Open_2023.jpg", 52, 34, "#c2410c"),
    photo!("chenlong", "Chen Long", "Ian Patterson", "CC BY 2.0", "Chen_Long_(London_2012).jpg", 58, 20, "#c81d4e"),
    photo!("gade", "Peter Gade", "Manuel Rösler / petergade.net", "CC BY 2.0", "Badminton_Peter_Gade.jpg", 62, 16, "#2a4fa8"),
    photo!("smash", "Cú đập", "Murray Foubister", "CC BY-SA 2.0", "2014_US_Open_Grand_Prix_Gold_-_Men%27s_singles_final_match.jpg", 9, 40, "#6a2fc0"),
    photo!("arena", "Nhà thi đấu", "Murray Foubister", "CC BY-SA 2.0", "US_Open_Badminton_Championships-_Orange_County_California_(15445381744).jpg", 50, 45, "#08744c"),
];

/// Khoá lạ (bản app mới hơn gửi sang) thì dùng ảnh nhà thi đấu.
pub fn photo(key: &str) -> &'static Photo {
    PHOTOS.iter().find(|p| p.key == key).unwrap_or(&PHOTOS[10])
}

/// Mỗi ảnh một lớp CSS nên dùng bao nhiêu chỗ cũng chỉ tải một lần.
/// Web: file riêng (service worker lưu sẵn). Bản cài: nhúng thẳng.
pub fn photo_css() -> String {
    PHOTOS
        .iter()
        .map(|p| {
            #[cfg(target_arch = "wasm32")]
            let src = format!("photo/{}.webp", p.key);
            #[cfg(not(target_arch = "wasm32"))]
            let src = {
                use base64::{Engine, engine::general_purpose::STANDARD as B64};
                format!("data:image/webp;base64,{}", B64.encode(p.bytes))
            };
            // Nhà thi đấu còn là nền cả app.
            let page = if p.key == "arena" { format!("body::before{{background-image:linear-gradient(#053a2899,#06603db8 34vh,#078a50f0 78vh),url({src})}}\n") } else { String::new() };
            page + &format!(".ph-{}{{background-image:url({src});background-position:{}% {}%}}\n", p.key, p.focus.0, p.focus.1)
        })
        .collect::<String>()

}

/// Ảnh động 3D tự dựng (`tools/art`), lặp vô hạn. Một lớp CSS mỗi ảnh, như ảnh nền.
#[cfg(not(target_arch = "wasm32"))]
macro_rules! art {
    ($($n:literal),*) => { [$(($n, include_bytes!(concat!("../assets/art/", $n, ".webp")) as &[u8])),*] };
}
#[cfg(not(target_arch = "wasm32"))]
static ART: [(&str, &[u8]); 12] = art!("rally", "shuttle", "trophy", "tier0", "tier1", "tier2", "tier3", "tier4", "tier5", "tier6", "tier7", "tier8");
#[cfg(target_arch = "wasm32")]
static ART: [&str; 12] = ["rally", "shuttle", "trophy", "tier0", "tier1", "tier2", "tier3", "tier4", "tier5", "tier6", "tier7", "tier8"];

pub fn art_css() -> String {
    #[cfg(target_arch = "wasm32")]
    return ART.iter().map(|n| format!(".art-{n}{{background-image:url(art/{n}.webp)}}\n")).collect();
    #[cfg(not(target_arch = "wasm32"))]
    {
        use base64::{Engine, engine::general_purpose::STANDARD as B64};
        ART.iter().map(|(n, b)| format!(".art-{n}{{background-image:url(data:image/webp;base64,{})}}\n", B64.encode(b))).collect()
    }
}

/// Ảnh động trang trí. Tắt chuyển động thì ẩn, nên chỗ dùng phải còn nghĩa khi không có nó.
#[component]
pub fn Art(k: &'static str, #[props(default)] class: &'static str) -> Element {
    rsx! { i { class: "art art-{k} {class}", "aria-hidden": "true" } }
}

/// Ảnh nền. `clip`: trên web, fx.js phát clip trận đấu thật cùng khoá (`assets/clips`) đè lên ảnh khi ô này
/// đang hiện trên màn hình; `wide` lấy bản khổ rộng. Chưa tải xong, tắt chuyển động hay máy yếu thì còn ảnh.
#[component]
pub fn Bg(k: String, #[props(default)] clip: bool, #[props(default)] wide: bool) -> Element {
    let p = photo(&k);
    let on = (clip && cfg!(target_arch = "wasm32")).then_some(p.key);
    rsx! { div { class: "photo ph-{p.key}", "aria-hidden": "true", "data-clip": on, "data-wide": (on.is_some() && wide).then_some("1") } }
}

/// Thần tượng của người chơi: ảnh tròn và tên. Clip nền là cảnh trận đấu, không nhất thiết có đúng người này.
#[component]
pub fn Idol(k: String, #[props(default)] bare: bool) -> Element {
    let p = photo(&k);
    rsx! { span { class: if bare { "idol bare" } else { "idol" }, title: "Thần tượng: {p.name}", i { class: "ph-{p.key}" } if !bare { span { small { "Thần tượng" } "{p.name}" } } } }
}

// ───────────────────────── Chỉ số ─────────────────────────

pub const REAL_AXES: [&str; 6] = ["Ghi điểm", "Phòng thủ", "Giao cầu", "Bản lĩnh", "Bền bỉ", "Phong độ"];
pub const SELF_AXES: [&str; 6] = ["Đập cầu", "Phòng thủ", "Trên lưới", "Tốc độ", "Thể lực", "Chiến thuật"];
pub const STYLES: [&str; 5] = ["Tấn công", "Phản công", "Toàn diện", "Lưới", "Bền bỉ"];
pub const HANDS: [&str; 2] = ["Tay phải", "Tay trái"];

/// Số liệu thô của một người qua các trận đã kết thúc.
#[derive(Default, Debug, Clone)]
pub struct Tally {
    /// (điểm mình, điểm đối thủ) từng ván, cũ → mới.
    games: Vec<(u8, u8)>,
    /// Ván này là ván thứ mấy trong trận (0 = ván đầu).
    order: Vec<usize>,
    /// Pha đội mình giao cầu: (thắng, tổng).
    serve: (u32, u32),
    /// Kết quả từng trận, cũ → mới.
    matches: Vec<bool>,
}

impl Tally {
    /// Sáu chỉ số 25–99 theo `REAL_AXES`. Chưa đủ dữ liệu thì `None`, không đoán (luật A11).
    pub fn axes(&self) -> [Option<u8>; 6] {
        let scale = |r: f32| (25.0 + 74.0 * r.clamp(0.0, 1.0)).round() as u8;
        let rate = |v: Vec<bool>, min: usize| (v.len() >= min).then(|| scale(v.iter().filter(|x| **x).count() as f32 / v.len() as f32));
        let n = self.games.len() as f32;
        let mean = |f: fn(&(u8, u8)) -> u8| self.games.iter().map(|g| f(g).min(21) as f32).sum::<f32>() / n;
        let enough = self.games.len() >= 2;
        let form = {
            let last: Vec<bool> = self.matches.iter().rev().take(10).copied().collect();
            // Trận mới nặng hơn: trọng số 10, 9, 8…
            let (w, t) = last.iter().enumerate().fold((0.0, 0.0), |(w, t), (i, x)| {
                let k = 10.0 - i as f32;
                (w + if *x { k } else { 0.0 }, t + k)
            });
            (last.len() >= 2).then(|| scale(w / t))
        };
        [
            enough.then(|| scale((mean(|g| g.0) - 5.0) / 16.0)),
            enough.then(|| scale((26.0 - mean(|g| g.1)) / 18.0)),
            (self.serve.1 >= 20).then(|| scale((self.serve.0 as f32 / self.serve.1 as f32 - 0.2) / 0.6)),
            rate(self.games.iter().filter(|g| g.0.abs_diff(g.1) <= 3).map(|g| g.0 > g.1).collect(), 2),
            rate(self.games.iter().zip(&self.order).filter(|x| *x.1 > 0).map(|(g, _)| g.0 > g.1).collect(), 2),
            form,
        ]
    }
}

pub fn overall(a: &[Option<u8>; 6]) -> Option<u32> {
    let v: Vec<u32> = a.iter().flatten().map(|x| *x as u32).collect();
    (v.len() >= 4).then(|| (v.iter().sum::<u32>() + v.len() as u32 / 2) / v.len() as u32)
}

/// Danh hiệu theo trục mạnh nhất, cùng thứ tự với `REAL_AXES`.
const TITLES: [&str; 6] = ["Cây săn điểm", "Bức tường", "Bậc thầy giao cầu", "Vua ván sát nút", "Cỗ máy bền bỉ", "Tay vợt vào phom"];

/// Lối chơi đọc từ chỉ số thực chiến: (danh hiệu, trục mạnh nhất, trục yếu nhất nếu thật sự kém hơn).
/// Chưa đủ chỉ số để có điểm tổng thì không đặt tên (luật A11).
pub fn persona(v: &[Option<u8>; 6]) -> Option<(&'static str, usize, Option<usize>)> {
    overall(v)?;
    let have: Vec<(u8, usize)> = (0..6).filter_map(|i| Some((v[i]?, i))).collect();
    // Bằng nhau thì lấy trục đứng trước.
    let top = have.iter().max_by_key(|x| (x.0, std::cmp::Reverse(x.1)))?;
    let low = have.iter().min_by_key(|x| (x.0, x.1))?;
    // Chỉ khen khi thật sự có trục khá.
    let title = if top.0 >= 60 { TITLES[top.1] } else { "Đang tìm lối chơi" };
    Some((title, top.1, (low.0 < top.0).then_some(low.1)))
}

pub fn tally(st: &State, viewer: &AccountId, who: &AccountId) -> Tally {
    let mut t = Tally::default();
    for m in st.feed(viewer).into_iter().rev() {
        let (Some(win), Some(teams), Some(r)) = (game::won(m, who), &m.teams, &m.result) else { continue };
        let Some(team) = teams.team_of(who) else { continue };
        t.matches.push(win);
        for (i, (a, b)) in r.games.iter().enumerate() {
            t.games.push(if team == Team::A { (*a, *b) } else { (*b, *a) });
            t.order.push(i);
        }
        let setup = Setup { format: m.format, first_server: teams.first_server, first_server_player: teams.server_player, first_receiver_player: teams.receiver_player };
        let (Some(rallies), Ok(mut b)) = (&r.rallies, Scoreboard::new(setup)) else { continue };
        for w in rallies {
            let server = b.state().server;
            if b.point(*w).is_err() {
                break;
            }
            if server == team {
                t.serve.1 += 1;
                t.serve.0 += u32::from(*w == team);
            }
        }
    }
    t
}

/// Vòng tròn sáu nhánh. `other` là người để so sánh (nét đứt).
#[component]
pub fn Radar(labels: [&'static str; 6], v: [Option<u8>; 6], #[props(default)] other: Option<[Option<u8>; 6]>, #[props(default)] mini: bool) -> Element {
    let r0 = 92.0f32;
    let at = |i: usize, r: f32| {
        let a = (i as f32 * 60.0 - 90.0).to_radians();
        (170.0 + a.cos() * r, 140.0 + a.sin() * r)
    };
    // Trục chưa có dữ liệu thì nối thẳng hai trục bên cạnh, không vẽ thành số 0.
    let shape = |v: &[Option<u8>; 6]| (0..6).filter_map(|i| v[i].map(|x| at(i, r0 * x as f32 / 100.0))).map(|(x, y)| format!("{x:.1},{y:.1}")).collect::<Vec<_>>().join(" ");
    let spokes: String = (0..6).map(|i| { let (x, y) = at(i, r0); format!("M170 140L{x:.1} {y:.1}") }).collect();
    let desc = (0..6).map(|i| format!("{} {}", labels[i], v[i].map_or("chưa có".into(), |x| x.to_string()))).collect::<Vec<_>>().join(", ");
    let vb = if mini { "72 42 196 196" } else { "0 0 340 280" };
    rsx! {
        svg { class: if mini { "radar mini" } else { "radar" }, view_box: vb, role: "img", "aria-label": "{desc}",
            circle { class: "disc", cx: "170", cy: "140", r: "{r0}" }
            for k in [0.25, 0.5, 0.75] { circle { key: "{k}", class: "ringline", cx: "170", cy: "140", r: "{r0 * k}" } }
            path { class: "ringline", d: "{spokes}" }
            circle { class: "rim", cx: "170", cy: "140", r: "{r0}" }
            g { class: "grow-in",
                polygon { class: "area", points: shape(&v) }
                if let Some(o) = &other { polygon { class: "area2", points: shape(o) } }
                for i in 0..6 {
                    if let Some(x) = v[i] {
                        circle { key: "{i}", class: "tip", cx: "{at(i, r0 * x as f32 / 100.0).0:.1}", cy: "{at(i, r0 * x as f32 / 100.0).1:.1}", r: if mini { "6" } else { "4.500" } }
                    }
                }
            }
            if !mini {
                for i in 0..6 {
                    {
                        let (x, y) = at(i, r0 + 13.0);
                        let anchor = match i { 0 | 3 => "middle", 1 | 2 => "start", _ => "end" };
                        let y = match i { 0 => y - 16.0, 3 => y + 17.0, _ => y };
                        rsx! {
                            g { key: "{i}",
                                text { class: "rv", x: "{x:.0}", y: "{y:.0}", text_anchor: anchor, {v[i].map_or("–".to_string(), |x| x.to_string())} }
                                text { class: "rl", x: "{x:.0}", y: "{y + 15.0:.0}", text_anchor: anchor, "{labels[i]}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Khối chỉ số ở hồ sơ: Thực chiến (tính từ trận) / Tự chấm. Xem hồ sơ bạn thì chồng thêm chỉ số của mình.
#[component]
pub fn SkillCard(p: AccountId) -> Element {
    let st = (ctx().st)();
    let me = backend::identity().map(|i| i.account()).unwrap_or(p);
    let real = tally(&st, &me, &p).axes();
    let own = |id: &AccountId| st.accounts.get(id).and_then(|a| a.card.skills).map(|s| s.map(Some));
    let mine = own(&p);
    let mut tab = use_signal(|| None::<bool>);
    let show_self = tab().unwrap_or(overall(&real).is_none() && mine.is_some());
    let (labels, v) = if show_self { (SELF_AXES, mine.unwrap_or_default()) } else { (REAL_AXES, real) };
    let other = (p != me)
        .then(|| if show_self { own(&me) } else { Some(tally(&st, &me, &me).axes()) })
        .flatten()
        .filter(|o| o.iter().any(|x| x.is_some()));
    let any = v.iter().any(|x| x.is_some());
    let accent = photo(&backend::banner(&st, &p)).accent;
    let kind = persona(&real);
    rsx! {
        div { class: "card skills", style: "--me:{accent}",
            if let (Some((title, top, low)), false) = (kind, show_self) {
                div { class: "persona",
                    b { "{title}" }
                    span { "Mạnh nhất: {REAL_AXES[top]}" if let Some(i) = low { ". " if p == me { "Cần luyện" } else { "Điểm yếu" } ": {REAL_AXES[i]}" } }
                }
            }
            div { class: "row spread",
                h3 { "Chỉ số" }
                if let Some(o) = overall(&v) { div { class: "ovr", small { "Tổng" } "{o}" } }
            }
            div { class: "seg",
                button { class: if show_self { "" } else { "on" }, onclick: move |_| tab.set(Some(false)), "Thực chiến" }
                button { class: if show_self { "on" } else { "" }, onclick: move |_| tab.set(Some(true)), "Tự chấm" }
            }
            Radar { key: "{show_self}", labels, v, other }
            if other.is_some() {
                div { class: "legend center-row", span { i { class: "k-me" } "{st.name(&p)}" } span { i { class: "k-you" } "Bạn" } }
            }
            if show_self {
                p { class: "muted small center", if any { "Do {st.name(&p)} tự chấm, chỉ để tham khảo." } else if p == me { "Bạn chưa tự chấm. Mở “Trang trí thẻ” ở trang này để chấm sáu kỹ năng." } else { "Người này chưa tự chấm." } }
            } else {
                if !any { p { class: "center", "Đánh xong 2 trận là vòng chỉ số bắt đầu hiện." } }
                else if kind.is_none() { p { class: "muted small center", "Đủ bốn chỉ số là có điểm tổng và danh hiệu lối chơi." } }
                details {
                    summary { class: "muted small", "Tính thế nào?" }
                    p { class: "muted small", "Lấy từ các trận đã có kết quả, thang 25 đến 99. Ghi điểm: số điểm trung bình mỗi ván. Phòng thủ: ít để đối thủ ghi điểm. Giao cầu: tỉ lệ thắng pha khi đội mình giao (cần trận bấm điểm, từ 20 pha). Bản lĩnh: thắng các ván sát nút, cách 3 điểm trở xuống. Bền bỉ: thắng từ ván hai trở đi. Phong độ: 10 trận gần nhất, trận mới nặng hơn. Đánh đôi thì tính theo cả đội. Dấu – là chưa đủ dữ liệu." }
                }
            }
        }
    }
}

// ───────────────────────── Thẻ ─────────────────────────

/// Khối lớn đầu Sảnh và Hồ sơ: ảnh nền, tên, câu nói, hạng, thành tích.
#[component]
pub fn PlayerHero(p: AccountId, #[props(default)] stage: bool, children: Element) -> Element {
    let c = ctx();
    let st = (c.st)();
    let me = backend::identity().map(|i| i.account()).unwrap_or(p);
    let mut kind = use_signal(|| Kind::Singles);
    let h = st.head(&p, kind(), &rating::Ruleset::v1());
    let (elo, games) = (h.rating, h.games);
    let ix = tier_ix(elo, games);
    let (pct, hint) = tier_progress(elo, games);
    let s = stats(&st, &me, &p, Some(kind()));
    let full = st.display(&p);
    let (name, tag) = full.rsplit_once('#').unwrap_or((&full, ""));
    let ph = photo(&backend::banner(&st, &p));
    let card = st.accounts.get(&p).map(|a| a.card.clone()).unwrap_or_default();
    let fr = crate::fun::frame(crate::fun::full_weeks(&st.feed(&me), &p));
    let title = persona(&tally(&st, &me, &p).axes()).map(|x| x.0);
    rsx! {
        section { class: if stage { "hero stage {fr}" } else { "hero {fr}" }, style: "--me:{ph.accent}",
            div { class: "hero-photo",
                Bg { k: ph.key, clip: true, wide: stage }
                i { class: "sweep", "aria-hidden": "true" }
                div { class: "hero-top",
                    Idol { k: ph.key }
                    div { class: "seg mini",
                        button { class: if kind() == Kind::Singles { "on" } else { "" }, onclick: move |_| kind.set(Kind::Singles), "Đơn" }
                        button { class: if kind() == Kind::Doubles { "on" } else { "" }, onclick: move |_| kind.set(Kind::Doubles), "Đôi" }
                    }
                }
                div { class: "hero-who",
                    Who { p, size: 64, frame: "white" }
                    div { class: "grow",
                        div { class: "hero-name", "{name}" }
                        div { class: "tag", "#{tag}"
                            if backend::is_admin(&p) { span { class: "pill gold", Ic { n: "crown" } "Admin" } }
                            if let Some(t) = title { span { class: "pill title", "{t}" } }
                            if !card.style.is_empty() { span { class: "pill", "{card.style}" } }
                            if !card.hand.is_empty() { span { class: "pill", "{card.hand}" } }
                        }
                        if !card.motto.is_empty() { div { class: "motto", "“{card.motto}”" } }
                    }
                }
            }
            div { class: "hero-rank",
                TierBadge { ix, size: 104 }
                div { class: "grow",
                    div { class: "row spread", span { class: "tiername", "{fmt::tier(elo, games)}" } span { class: "elo", b { "data-n": "{elo}", "{elo}" } small { "ELO" } } }
                    div { class: "bar", div { style: "width:{pct}%" } }
                    div { class: "small muted", "{hint}" }
                }
            }
            if s.total() == 0 {
                div { class: "statrow zero", span { if p == me { "Bạn chưa đánh trận {fmt::kind(kind()).to_lowercase()} nào. " } else { "Chưa có trận {fmt::kind(kind()).to_lowercase()} nào. " } "Ai cũng bắt đầu từ {rating::Ruleset::v1().initial} điểm." } }
            } else {
            div { class: "statrow",
                div { b { "{s.total()}" } span { "Trận" } }
                div { b { "{s.rate()}" } span { "Tỉ lệ thắng" } }
                div {
                    b { if s.streak == 0 { "–" } else { "{s.streak.abs()}" } }
                    span { if s.streak < 0 { "Thua liền" } else { "Thắng liền" } }
                }
                div { if s.recent.is_empty() { b { "–" } } else { Form { recent: s.recent.clone() } } span { "Gần đây" } }
            }
            }
            {children}
        }
    }
}

/// Thẻ sưu tầm nhỏ: ảnh nền, ELO, tên. Bấm để mở hồ sơ.
#[component]
pub fn MiniCard(p: AccountId) -> Element {
    let c = ctx();
    let st = (c.st)();
    let rules = rating::Ruleset::v1();
    let (a, b) = (st.head(&p, Kind::Singles, &rules), st.head(&p, Kind::Doubles, &rules));
    let (best, label) = if b.rating > a.rating { (b, "Đôi") } else { (a, "Đơn") };
    let ph = photo(&backend::banner(&st, &p));
    let me = backend::identity().map(|i| i.account()).unwrap_or(p);
    let list = st.feed(&me);
    let fr = crate::fun::frame(crate::fun::full_weeks(&list, &p));
    let (w, l) = crate::fun::duel(&list, &me, &p).score();
    rsx! {
        button { class: "minicard tilt {fr}", style: "--me:{ph.accent}", onclick: move |_| c.go(Screen::Player(p)),
            Bg { k: ph.key, clip: true }
            span { class: "mc-elo", "{best.rating}" small { "{label}" } }
            span { class: "mc-name", "{st.name(&p)}" if w + l > 0 { small { "Bạn {w}:{l}" } } }
        }
    }
}

/// Thẻ lớn ở trang Bạn bè: ảnh, ELO hai nội dung, hạng, phong độ.
#[component]
pub fn PlayerCard(p: AccountId) -> Element {
    let c = ctx();
    let st = (c.st)();
    let rules = rating::Ruleset::v1();
    let (a, b) = (st.head(&p, Kind::Singles, &rules), st.head(&p, Kind::Doubles, &rules));
    let (best, label) = if b.rating > a.rating { (b, "Đánh đôi") } else { (a, "Đánh đơn") };
    let ph = photo(&backend::banner(&st, &p));
    let me = backend::identity().map(|i| i.account()).unwrap_or(p);
    let s = stats(&st, &me, &p, None);
    let fr = crate::fun::frame(crate::fun::full_weeks(&st.feed(&me), &p));
    rsx! {
        button { class: "pcard tilt {fr}", style: "--me:{ph.accent}", onclick: move |_| c.go(Screen::Player(p)),
            Bg { k: ph.key, clip: true }
            i { class: "glare", "aria-hidden": "true" }
            span { class: "pc-top",
                span { class: "pc-elo", b { "data-n": "{best.rating}", "{best.rating}" } small { "{label}" } }
                TierBadge { ix: tier_ix(best.rating, best.games), size: 66 }
            }
            span { class: "pc-name", Idol { k: ph.key, bare: true } "{st.name(&p)}" }
            span { class: "pc-foot",
                if s.recent.is_empty() { span { "Chưa đánh trận nào" } }
                else { Form { recent: s.recent.clone() } span { "Thắng {s.rate()}" } }
            }
            span { class: "pc-two", span { "Đơn" b { "{a.rating}" } } span { "Đôi" b { "{b.rating}" } } }
        }
    }
}

/// Chọn ảnh nền.
#[component]
pub fn BannerPicker(value: Signal<String>) -> Element {
    rsx! {
        div { class: "banners",
            for p in PHOTOS.iter() {
                button { key: "{p.key}", class: if value() == p.key { "on" } else { "" }, "aria-pressed": value() == p.key, onclick: move |_| value.set(p.key.into()),
                    Bg { k: p.key }
                    span { "{p.name}" }
                }
            }
        }
    }
}

#[component]
pub fn Credits() -> Element {
    rsx! {
        details { class: "card small",
            summary { Ic { n: "photo" } "Nguồn ảnh và clip" }
            p { "Ảnh vận động viên và sân đấu lấy từ Wikimedia Commons theo giấy phép của từng ảnh, đã cắt khung. Các vận động viên không liên quan và không bảo trợ app này." }
            p { "Clip ở banner: cảnh giải "
                a { href: "https://commons.wikimedia.org/wiki/File:%E4%B8%AD%E5%9B%BD(%E7%A6%8F%E5%B7%9E)%E7%BE%BD%E6%AF%9B%E7%90%83%E5%85%AC%E5%BC%80%E8%B5%9B%E8%90%BD%E5%B9%95_%E4%B8%AD%E5%9B%BD%E9%80%89%E6%89%8B%E5%A4%BA%E5%A5%B3%E5%8D%95%E3%80%81%E6%B7%B7%E5%8F%8C%E4%B8%A4%E5%86%A0.webm", target: "_blank", rel: "noopener", "Fuzhou China Open 2019" }
                " · 中国新闻网 (China News Service) · CC BY 3.0 · đã cắt khung, chỉnh màu, ghép pha và bỏ tiếng. Người trong clip không nhất thiết là thần tượng ghi trên banner."
            }
            for p in PHOTOS.iter() {
                p { key: "{p.key}", a { href: p.credit.2, target: "_blank", rel: "noopener", "{p.name}" } " · {p.credit.0} · {p.credit.1}" }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axes_need_data_and_reward_winning() {
        assert_eq!(Tally::default().axes(), [None; 6]);
        assert_eq!(overall(&[None; 6]), None);
        let strong = Tally { games: vec![(21, 9), (21, 18), (21, 19)], order: vec![0, 1, 1], serve: (30, 40), matches: vec![true, true] }.axes();
        let weak = Tally { games: vec![(9, 21), (18, 21), (19, 21)], order: vec![0, 1, 1], serve: (8, 40), matches: vec![false, false] }.axes();
        for i in 0..6 {
            let (s, w) = (strong[i].unwrap(), weak[i].unwrap());
            assert!(s > w && (25..=99).contains(&s) && (25..=99).contains(&w), "{} {s} {w}", REAL_AXES[i]);
        }
        // Chỉ một trận nhập tay: chưa đủ để nói về giao cầu hay phong độ.
        let one = Tally { games: vec![(21, 5), (21, 7)], order: vec![0, 1], serve: (0, 0), matches: vec![true] }.axes();
        assert!(one[0].is_some() && one[2].is_none() && one[3].is_none() && one[5].is_none());
        // Trận mới nặng hơn trận cũ.
        let form = |m: Vec<bool>| Tally { matches: m, ..Default::default() }.axes()[5].unwrap();
        assert!(form(vec![false, true]) > form(vec![true, false]));
    }

    #[test]
    fn persona_needs_enough_axes() {
        assert_eq!(persona(&[Some(90), Some(80), Some(70), None, None, None]), None, "ba chỉ số chưa đủ để đặt tên");
        assert_eq!(persona(&[Some(60), Some(92), Some(92), None, Some(40), None]), Some((TITLES[1], 1, Some(4))));
        assert_eq!(persona(&[Some(40); 6]), Some(("Đang tìm lối chơi", 0, None)), "đều nhau thì không chê trục nào");
    }

    #[test]
    fn unknown_banner_falls_back() {
        assert_eq!(photo("khong-co").key, "arena");
        let mut k: Vec<_> = PHOTOS.iter().map(|p| p.key).collect();
        k.sort();
        k.dedup();
        assert_eq!(k.len(), PHOTOS.len());
    }
}
