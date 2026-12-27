//! Phần "game" của giao diện: icon, huy hiệu người chơi, huy hiệu hạng, sân cầu, thống kê, biểu đồ.
//! Hình ở đây là SVG tự vẽ; ảnh nền và chỉ số người chơi ở `card.rs`. Không blur để máy yếu vẫn mượt.

use crate::{Screen, backend, ctx, fmt};
use badminton_core::AccountId;
use badminton_core::state::{Match, Phase, State};
use dioxus::prelude::*;
use scoring::{Court, Kind, Scoreboard, Setup, Team};
use std::rc::Rc;
use std::sync::LazyLock;

/// CSS kèm font Saira Condensed (OFL, đủ dấu tiếng Việt) nhúng sẵn, để offline vẫn đúng chữ.
pub static CSS: LazyLock<String> = LazyLock::new(|| {
    use base64::{Engine, engine::general_purpose::STANDARD as B64};
    let face = |w: u32, bytes: &[u8], range: &str| {
        format!(
            "@font-face{{font-family:Saira;font-weight:{w};font-display:block;src:url(data:font/woff2;base64,{}) format('woff2');unicode-range:{range}}}\n",
            B64.encode(bytes)
        )
    };
    const VI: &str = "U+0102-0103,U+0110-0111,U+0128-0129,U+0168-0169,U+01A0-01A1,U+01AF-01B0,U+0300-0301,U+0303-0304,U+0308-0309,U+0323,U+0329,U+1EA0-1EF9,U+20AB";
    const LATIN: &str = "U+0000-00FF,U+0131,U+0152-0153,U+02BB-02BC,U+02C6,U+02DA,U+02DC,U+2000-206F,U+2122,U+2191,U+2193,U+2212";
    let mut s = String::new();
    s += &face(600, include_bytes!("../assets/saira-vietnamese-600.woff2"), VI);
    s += &face(600, include_bytes!("../assets/saira-latin-600.woff2"), LATIN);
    s += &face(800, include_bytes!("../assets/saira-vietnamese-800.woff2"), VI);
    s += &face(800, include_bytes!("../assets/saira-latin-800.woff2"), LATIN);
    s += include_str!("style.css");
    s += include_str!("css/match.css");
    s += include_str!("css/social.css");
    s + &crate::card::photo_css() + &crate::card::art_css()
});

// ───────────────────────── Icon ─────────────────────────

fn icon_path(n: &str) -> &'static str {
    match n {
        "home" => "M3 11 12 4l9 7M6 9v11h12V9M10 20v-6h4v6",
        "friends" => "M9 11a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7ZM2.5 20c.4-4 3-6 6.5-6s6.100 2 6.500 6M16 4.500a3.200 3.200 0 0 1 0 6M18 14.500c2.200.7 3.300 2.600 3.500 5.500",
        "play" => "M4 4l9.500 9.500M20 4l-9.500 9.500M4 4v4l8 8M20 4v4l-8 8M6 15l3 3M18 15l-3 3M7.500 16.500 4 20M16.500 16.500 20 20",
        "trophy" => "M7 4h10v6a5 5 0 0 1-10 0V4ZM7 6H3.500c0 3.500 1.500 5 4 5M17 6h3.500c0 3.500-1.500 5-4 5M12 15v3M8 20.500h8M9.500 18h5",
        "user" => "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8ZM4 20.500c.6-4.500 3.600-6.500 8-6.500s7.400 2 8 6.500",
        "cloudoff" => "M8 18.500H7a4.500 4.500 0 0 1-1-8.900M9.500 6.200A6 6 0 0 1 17.700 11a3.800 3.800 0 0 1 2.600 6M4 4l16 16",
        "motion" => "M3 8h9M3 12h6M3 16h9M14 6l6 6-6 6",
        "sync" => "M20 5v5h-5M4 19v-5h5M19.500 10A8 8 0 0 0 5.500 7.500M4.500 14a8 8 0 0 0 14 2.500",
        "link" => "M10 14a4 4 0 0 0 6 .5l3-3a4 4 0 0 0-5.600-5.600L12 7.200M14 10a4 4 0 0 0-6-.5l-3 3a4 4 0 0 0 5.600 5.600l1.400-1.300",
        "camera" => "M3 7h11v10H3zM14 10.500 21 7v10l-7-3.500",
        "scan" => "M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4M7 14l3-4 3 3 4-5",
        "photo" => "M3 5h18v14H3zM3 16l5-5 4 4 3-3 6 5M15.500 9.500h.01",
        "chat" => "M4 5h16v11H10l-5 4v-4H4z",
        "next" => "M9 5l7 7-7 7",
        "back" => "M15 5l-7 7 7 7",
        "check" => "M4.500 12.500 10 18 20 6.500",
        "x" => "M6 6l12 12M18 6 6 18",
        "crown" => "M3 7l4.500 4L12 5l4.500 6L21 7l-2 11H5z",
        "lock" => "M5 11h14v9H5zM8 11V8a4 4 0 0 1 8 0v3",
        "trash" => "M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v5M14 11v5",
        "edit" => "M4 20h4L19.500 8.500l-4-4L4 16zM13 7l4 4",
        "undo" => "M8 5 4 9l4 4M4 9h10a5.500 5.500 0 0 1 0 11H9",
        "whistle" => "M3 9h10l7-2v4h-4a5.500 5.500 0 1 1-10 2L3 13zM10.500 15.500h.01",
        "swap" => "M4 8h15M15 4l4 4-4 4M20 16H5M9 12l-4 4 4 4",
        "copy" => "M8 8h12v12H8zM16 8V4H4v12h4",
        "plus" => "M12 5v14M5 12h14",
        "fire" => "M12.500 3c.5 4 5.500 5.500 5.500 11a6 6 0 0 1-12 0c0-3 2-4 2.500-6.500C10 8.500 10.500 9.500 10.500 11c1.700-2 2.200-4.500 2-8Z",
        "star" => "M12 3.500 14.600 9l6 .8-4.400 4.200 1 6-5.200-2.900L6.800 20l1-6-4.400-4.200 6-.8z",
        "shield" => "M12 3 20 6v6c0 5-3.500 7.500-8 9-4.500-1.500-8-4-8-9V6z",
        "device" => "M7 3h10v18H7zM11 18h2",
        "gear" => "M12 15.500a3.500 3.500 0 1 0 0-7 3.500 3.500 0 0 0 0 7ZM12 2.500v3M12 18.500v3M2.500 12h3M18.500 12h3M5.300 5.300l2.100 2.100M16.600 16.600l2.100 2.100M18.700 5.300l-2.100 2.100M7.400 16.600l-2.100 2.100",
        "handshake" => "M3 7l5-1 4 2 4-2 5 1v8l-3 1-6 4-6-4-3-1zM12 8l-3 4c1.500 1 3 .5 4-1l5 5",
        "sound" => "M4 9h4l5-4v14l-5-4H4zM16.500 9a4 4 0 0 1 0 6M19 6.500a8 8 0 0 1 0 11",
        "voice" => "M12 3a3 3 0 0 0-3 3v5a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3ZM6 11a6 6 0 0 0 12 0M12 17v4",
        "share" => "M12 15V4M8 8l4-4 4 4M5 12v8h14v-8",
        "update" => "M12 20V9M6.500 14 12 8.500 17.500 14M5 4h14",
        "note" => "M5 3h10l4 4v14H5zM8 11h8M8 15h6",
        _ => "",
    }
}

#[component]
pub fn Ic(n: &'static str) -> Element {
    rsx! { svg { class: "ic", view_box: "0 0 24 24", "aria-hidden": "true", path { d: icon_path(n) } } }
}

// ───────────────────────── Huy hiệu người chơi ─────────────────────────

pub const AVATARS: [&str; 12] = ["🏸", "🦅", "🐯", "🦊", "🐼", "🐉", "⚡", "🔥", "🌊", "🍀", "⭐", "🎯"];

/// Lông cầu xoè từ núm, dùng chung cho huy hiệu và hạng. `n` cánh, xoè ±`spread` độ.
fn feathers(n: i32, spread: f32, len: f32, light: &str, dark: &str) -> String {
    let (top, mid) = (78.0 - len, 78.0 - len * 0.72);
    (0..n)
        .map(|i| {
            let a = if n == 1 { 0.0 } else { -spread + 2.0 * spread * i as f32 / (n - 1) as f32 };
            format!(
                "<g transform='rotate({a:.1} 50 78)'><path fill='{light}' d='M50 78 43 {mid:.1} 50 {top:.1}z'/><path fill='{dark}' d='M50 78 57 {mid:.1} 50 {top:.1}z'/></g>"
            )
        })
        .collect()
}

/// (màu nền, hình) cho 12 ảnh đại diện. Dữ liệu vẫn là emoji nên hợp với bản cũ.
fn emblem_art(e: &str) -> Option<(&'static str, String)> {
    // Vẽ nửa trái rồi lật sang phải.
    let mirror = |half: &str, mid: &str| format!("{half}<g transform='translate(100 0) scale(-1 1)'>{half}</g>{mid}");
    Some(match e {
        "🏸" => ("#1d5c63", format!(
            "<g transform='rotate(32 50 50) translate(0 4)'>{}<path d='M36 52Q50 45 64 52M40 62Q50 57 60 62' fill='none' stroke='#1d5c63' stroke-width='2'/><path d='M41 70h18l-2 13q-7 5-14 0z' fill='#f0564c'/></g>",
            feathers(5, 26.0, 60.0, "#fffaf0", "#cfd8d2"))),
        "🦅" => ("#3c4a78", mirror(
            "<path fill='#f4efe2' d='M50 16 30 26 20 50 36 62 50 84z'/><path fill='#d4d0c4' d='M20 50 36 62 50 84 44 60z'/><path fill='#1a2036' d='M24 40 47 51 44 58 30 51z'/><path fill='#ffc24a' d='M36 50 44 54 41 57z'/>",
            "<path fill='#ffb02e' d='M41 56h18l-9 30z'/><path fill='#d98a12' d='M50 56h9l-9 30z'/>")),
        "🐯" => ("#7a3512", mirror(
            "<path fill='#f08a24' d='M50 24 38 26 24 18 22 36 19 58 34 80 50 84z'/><path fill='#5b230a' d='M27 24 35 28 26 34zM50 24h-4l4 18zM40 27l-5 1 7 11zM20 48l14 5-15 3zM22 63l13 0-10 6z'/><path fill='#fff3dd' d='M50 60 37 64 41 78 50 82z'/><path fill='#fff3dd' d='M30 45 45 50 35 54z'/><path fill='#1a0d05' d='M36 48 42 50 37 52z'/>",
            "<path fill='#3a1406' d='M44 61h12l-6 8z'/>")),
        "🦊" => ("#51264a", mirror(
            "<path fill='#ff8133' d='M50 42 42 34 22 16 20 54 50 86z'/><path fill='#5e1d12' d='M26 24 36 36 26 42z'/><path fill='#fff1e2' d='M20 54 43 60 50 86z'/><path fill='#e0601a' d='M50 42 42 34 34 40 43 60 50 62z'/><path fill='#1b0b14' d='M30 50 43 56 34 58z'/>",
            "<path fill='#1b0b14' d='M44 77h12l-6 9z'/>")),
        "🐼" => ("#4d8a63", mirror(
            "<circle cx='27' cy='29' r='11' fill='#182024'/><path fill='#f7f5ee' d='M50 24 32 28 20 44 21 64 34 79 50 83z'/><path fill='#182024' d='M29 46 41 43 43 54 34 63 26 59z'/><circle cx='36.500' cy='51' r='3' fill='#fff'/>",
            "<path fill='#182024' d='M44 63h12l-6 7z'/>")),
        "🐉" => ("#5c1f2e", mirror(
            "<path fill='#ffd27a' d='M34 38 18 12 42 32z'/><path fill='#1f9a7c' d='M50 28 34 34 26 40 10 38 24 54 38 64 40 84 50 86z'/><path fill='#14705a' d='M10 38 24 54 26 40zM38 64 40 84 50 86 50 72z'/><path fill='#ffe14a' d='M29 48 43 55 34 58z'/><path fill='#0c2a23' d='M36 52 39 56 36 57zM43 76 47 79 44 80z'/>",
            "<path fill='#7ce0bd' d='M50 24 56 44 50 66 44 44z'/>")),
        "⚡" => ("#4b3d8f", "<path fill='#ffd83d' d='M60 12 27 54h20l-9 34 36-46H54z'/><path fill='#f2a71b' d='M60 12 47 54l-9 34 36-46H54z'/>".into()),
        "🔥" => ("#6e1d1d", "<path fill='#ff6a2b' d='M53 12c3 19 24 27 22 50-1 15-12 24-25 24S26 77 25 62c-1-13 9-19 11-30 7 4 9 9 9 15 7-8 10-20 8-35Z'/><path fill='#ffc83d' d='M50 86c-10 0-15-8-14-16 1-7 9-9 12-18 9 6 15 13 15 20 0 8-5 14-13 14Z'/>".into()),
        "🌊" => ("#154a86", "<path fill='#eaf8ff' d='M12 66c7-30 28-48 52-42 16 4 20 18 11 25-3-9-17-11-20 0-3 13 13 19 34 14l-8 12-31 14-31-13Z'/><path fill='#38a9e0' d='M20 68c7-22 23-36 40-34-13 5-17 18-10 28 7 9 20 11 33 8l-4 6-29 12-28-11Z'/>".into()),
        "🍀" => ("#17543a", {
            let leaf = "<path fill='#5fd07f' d='M50 50C38 45 28 36 34 26c5-8 14-5 16 2Z'/><path fill='#38a75c' d='M50 50C62 45 72 36 66 26c-5-8-14-5-16 2Z'/>";
            let mut s = String::from("<path d='M50 50q8 20 20 32' stroke='#38a75c' stroke-width='5' fill='none'/>");
            for a in [0, 90, 180, 270] { s += &format!("<g transform='rotate({a} 50 50)'>{leaf}</g>"); }
            s
        }),
        "⭐" => ("#7a5410", "<path fill='#ffd65c' d='M50 14 60 38l26 2-20 17 6 26-22-14-22 14 6-26-20-17 26-2z'/><path fill='#e3a321' d='M50 14 60 38 50 52zM86 40 66 57 50 52zM72 83 50 69V52zM28 83 34 57 50 52zM14 40l26-2 10 14z'/>".into()),
        "🎯" => ("#26323c", "<circle cx='50' cy='50' r='34' fill='#f0564c'/><circle cx='50' cy='50' r='25' fill='#fff6ea'/><circle cx='50' cy='50' r='16' fill='#f0564c'/><circle cx='50' cy='50' r='7' fill='#fff6ea'/><path d='M50 8v14M50 78v14M8 50h14M78 50h14' stroke='#fff6ea' stroke-width='5'/>".into()),
        _ => return None,
    })
}

/// Ảnh đại diện trong khung lục giác. `size` là chiều rộng (px).
#[component]
pub fn Emblem(e: String, #[props(default = 44)] size: u32, #[props(default)] frame: String) -> Element {
    const HEX: &str = "50,2 93,26 93,74 50,98 7,74 7,26";
    let art = emblem_art(&e);
    let bg = art.as_ref().map(|a| a.0).unwrap_or("#33424d");
    rsx! {
        svg { class: "emblem {frame}", view_box: "0 0 100 100", width: "{size}", height: "{size}", "aria-hidden": "true",
            polygon { points: HEX, fill: bg }
            polygon { points: "50,2 93,26 93,74 50,50", fill: "#ffffff14" }
            match art {
                Some((_, svg)) => rsx! { g { transform: "translate(11 11) scale(.78)", dangerous_inner_html: "{svg}" } },
                None => rsx! { text { x: "50", y: "66", font_size: "46", text_anchor: "middle", "{e}" } },
            }
            polygon { class: "ring", points: HEX, fill: "none" }
        }
    }
}

#[component]
pub fn Who(p: AccountId, #[props(default = 44)] size: u32, #[props(default)] frame: String) -> Element {
    let st = (ctx().st)();
    rsx! { Emblem { e: st.avatar(&p), size, frame } }
}

// ───────────────────────── Hạng ─────────────────────────

pub struct TierLook {
    pub name: &'static str,
    light: &'static str,
    dark: &'static str,
}

/// Cùng thứ tự với `Ruleset::v1().tiers`. Tên hiển thị tiếng Việt; tên trong luật giữ nguyên.
pub const TIERS: [TierLook; 8] = [
    TierLook { name: "Tân Binh", light: "#a9b4ba", dark: "#6d7a82" },
    TierLook { name: "Đồng", light: "#d99a6c", dark: "#96592f" },
    TierLook { name: "Bạc", light: "#e3ebef", dark: "#94a5af" },
    TierLook { name: "Vàng", light: "#ffd873", dark: "#c98e22" },
    TierLook { name: "Bạch Kim", light: "#8fe6d9", dark: "#2f9d94" },
    TierLook { name: "Kim Cương", light: "#a9cbff", dark: "#4a78dc" },
    TierLook { name: "Cao Thủ", light: "#e0a8ff", dark: "#8c46c9" },
    TierLook { name: "Đại Cao Thủ", light: "#ffb09c", dark: "#d4382f" },
];

/// Vị trí hạng; `None` khi chưa đủ số trận phân hạng.
pub fn tier_ix(r: i32, games: u32) -> Option<usize> {
    let rules = rating::Ruleset::v1();
    let t = rules.tier(r, games)?;
    rules.tiers.iter().position(|x| x == t)
}

/// (phần trăm thanh tiến độ, lời giải thích).
pub fn tier_progress(r: i32, games: u32) -> (f32, String) {
    let rules = rating::Ruleset::v1();
    match tier_ix(r, games) {
        None => {
            let left = rules.provisional_games - games;
            (games as f32 * 100.0 / rules.provisional_games as f32, format!("Còn {left} trận nữa để nhận hạng"))
        }
        Some(i) if i + 1 == TIERS.len() => (100.0, "Hạng cao nhất".into()),
        Some(i) => {
            let next = rules.tiers[i + 1].min_rating;
            let min = if i == 0 { rules.floor } else { rules.tiers[i].min_rating };
            (((r - min) * 100) as f32 / (next - min) as f32, format!("Còn {} điểm lên {}", next - r, TIERS[i + 1].name))
        }
    }
}

/// Huy hiệu hạng: quả cầu có số cánh tăng theo hạng. Chưa phân hạng thì chỉ có viền.
#[component]
pub fn TierBadge(ix: Option<usize>, #[props(default = 64)] size: u32) -> Element {
    let svg = match ix {
        None => {
            let f: String = [-28, 0, 28]
                .iter()
                .map(|a| format!("<path transform='rotate({a} 50 78)' d='M50 74 43 40 50 24 57 40z' fill='#18262e' stroke='#6f828b' stroke-width='2.500'/>"))
                .collect();
            format!("{f}<path d='M41 70h18l-2 14q-7 5-14 0z' fill='#6f828b'/>")
        }
        Some(i) => {
            let t = &TIERS[i];
            let n = [3, 3, 5, 5, 7, 7, 9, 9][i];
            let spread = [26., 30., 40., 46., 56., 62., 74., 82.][i];
            let back = if i >= 4 { format!("<g opacity='.45'>{}</g>", feathers(n + 1, spread + 10.0, 70.0, t.dark, t.dark)) } else { String::new() };
            let crown = if i >= 6 { format!("<path d='M39 97l-3-10 8 4 6-7 6 7 8-4-3 10z' fill='{}'/>", t.light) } else { String::new() };
            format!(
                "{back}{}<path d='M50 50 63 62 60 80 50 88 40 80 37 62z' fill='#0b151a' stroke='{}' stroke-width='3'/><path d='M50 58 57 65 50 80 43 65z' fill='{}'/><path d='M50 58 57 65 50 80z' fill='{}'/>{crown}",
                feathers(n, spread, 62.0, t.light, t.dark), t.light, t.light, t.dark
            )
        }
    };
    // Cỡ lớn dùng huy hiệu 3D động; bản vẽ SVG vẫn nằm cạnh để hiện khi tắt chuyển động.
    let big = (size >= 56).then(|| ix.unwrap_or(TIERS.len()));
    rsx! {
        if let Some(i) = big { i { class: "art tier3d art-tier{i}", style: "width:{size}px;height:{size}px", "aria-hidden": "true" } }
        svg { class: "tierbadge", view_box: "0 0 100 100", width: "{size}", height: "{size}", "aria-hidden": "true", dangerous_inner_html: "{svg}" }
    }
}

// ───────────────────────── Sân cầu ─────────────────────────

/// Sân đôi thật (6,1 × 13,4 m) nhìn từ sau đường biên cuối, đúng góc người chơi hay đặt máy quay.
static COURT: LazyLock<String> = LazyLock::new(|| {
    let p = |x: f32, y: f32, z: f32| {
        let d = y + 5.0;
        (200.0 + x * 311.0 / d, 30.0 + (2.6 - z) * 311.0 / d)
    };
    let mut s = String::from("<path class='floor' d='");
    let line = |s: &mut String, a: (f32, f32), b: (f32, f32)| {
        *s += &format!("M{:.1} {:.1}L{:.1} {:.1}", a.0, a.1, b.0, b.1);
    };
    let c = [p(-3.05, 0., 0.), p(3.05, 0., 0.), p(3.05, 13.4, 0.), p(-3.05, 13.4, 0.)];
    s += &format!("M{:.1} {:.1}L{:.1} {:.1}L{:.1} {:.1}L{:.1} {:.1}Z'/><path class='lines' d='", c[0].0, c[0].1, c[1].0, c[1].1, c[2].0, c[2].1, c[3].0, c[3].1);
    for x in [-3.05, -2.59, 2.59, 3.05] { line(&mut s, p(x, 0., 0.), p(x, 13.4, 0.)); }
    for y in [0., 0.76, 4.72, 8.68, 12.64, 13.4] { line(&mut s, p(-3.05, y, 0.), p(3.05, y, 0.)); }
    line(&mut s, p(0., 0., 0.), p(0., 4.72, 0.));
    line(&mut s, p(0., 8.68, 0.), p(0., 13.4, 0.));
    s += "'/><path class='net' d='";
    for i in 0..=24 { let x = -3.05 + 6.1 * i as f32 / 24.0; line(&mut s, p(x, 6.7, 0.79), p(x, 6.7, 1.55)); }
    for i in 0..4 { let z = 0.79 + 0.19 * i as f32; line(&mut s, p(-3.05, 6.7, z), p(3.05, 6.7, z)); }
    s += "'/><path class='tape' d='";
    line(&mut s, p(-3.05, 6.7, 1.55), p(3.05, 6.7, 1.55));
    for x in [-3.05, 3.05] { line(&mut s, p(x, 6.7, 0.), p(x, 6.7, 1.55)); }
    s + "'/>"
});

#[component]
pub fn CourtArt() -> Element {
    rsx! { svg { class: "courtart", view_box: "0 0 400 200", preserve_aspect_ratio: "xMidYMax slice", "aria-hidden": "true", dangerous_inner_html: "{*COURT}" } }
}

/// Sân nhìn từ trên: đội A bên trái, B bên phải; tô ô người giao và ô người nhận.
#[component]
pub fn ServeCourt(server: Team, court: Court, from: String, to: String) -> Element {
    // Quay mặt vào lưới, ô phải của A nằm phía dưới, ô phải của B nằm phía trên. Giao cầu chéo sân.
    let bottom_a = (court == Court::Right) == (server == Team::A);
    let serve_y = if bottom_a { 30.5 } else { 0.0 };
    let recv_y = 30.5 - serve_y;
    let (sx, rx) = if server == Team::A { (0.0, 86.8) } else { (86.8, 0.0) };
    let cls = if server == Team::A { "a" } else { "b" };
    let other = if server == Team::A { "b" } else { "a" };
    let (x1, x2) = (sx + 23.6, rx + 23.6);
    let (y1, y2) = (serve_y + 15.25, recv_y + 15.25);
    rsx! {
        svg { class: "servecourt", view_box: "-3 -3 140 67", role: "img", "aria-label": "{from} giao cho {to}",
            rect { x: "0", y: "0", width: "134", height: "61", class: "bg" }
            rect { x: "{sx}", y: "{serve_y}", width: "47.200", height: "30.500", class: "box {cls}" }
            rect { x: "{rx}", y: "{recv_y}", width: "47.200", height: "30.500", class: "box dim {other}" }
            path { class: "ln", d: "M0 0H134V61H0ZM0 4.600H134M0 56.400H134M7.600 0V61M126.400 0V61M47.200 0V61M86.800 0V61M0 30.500H47.200M86.800 30.500H134" }
            path { class: "nt", d: "M67-3V64" }
            path { class: "fly", d: "M{x1} {y1}Q67 {(y1 + y2) / 2.0 - 9.0} {x2} {y2}" }
            circle { cx: "{x1}", cy: "{y1}", r: "3.500", class: "dot-{cls}" }
        }
    }
}

// ───────────────────────── Thống kê ─────────────────────────

#[derive(Default, Clone, PartialEq)]
pub struct Stats {
    pub wins: u32,
    pub losses: u32,
    /// Dương = đang thắng liên tiếp, âm = đang thua liên tiếp.
    pub streak: i32,
    pub best: u32,
    pub points: u32,
    /// Mới nhất trước.
    pub recent: Vec<bool>,
    pub medals: Vec<(&'static str, &'static str, &'static str, bool)>,
}

impl Stats {
    pub fn total(&self) -> u32 {
        self.wins + self.losses
    }
    pub fn rate(&self) -> String {
        if self.total() == 0 { "–".into() } else { format!("{}%", (self.wins * 100 + self.total() / 2) / self.total()) }
    }
}

/// Người này thắng trận chưa; `None` nếu không chơi hoặc trận chưa có kết quả.
pub fn won(m: &Match, who: &AccountId) -> Option<bool> {
    if !matches!(m.phase, Phase::Settled | Phase::Confirmed) {
        return None;
    }
    Some(m.teams.as_ref()?.team_of(who)? == m.result.as_ref()?.winner)
}

/// Thống kê từ các trận `viewer` xem được (trận chưa đồng bộ thì chưa có).
pub fn stats(st: &State, viewer: &AccountId, who: &AccountId, kind: Option<Kind>) -> Stats {
    let mut s = Stats::default();
    let mut list: Vec<(&Match, bool)> = st
        .feed(viewer)
        .into_iter()
        .filter(|m| kind.is_none_or(|k| m.kind == k))
        .filter_map(|m| Some((m, won(m, who)?)))
        .collect();
    list.reverse(); // cũ → mới
    let (mut run, mut three, mut deuce, mut upset) = (0i32, false, false, false);
    for (m, w) in &list {
        let team = m.teams.as_ref().and_then(|t| t.team_of(who));
        if *w { s.wins += 1 } else { s.losses += 1 }
        run = if *w { run.max(0) + 1 } else { run.min(0) - 1 };
        s.best = s.best.max(run.max(0) as u32);
        let Some(r) = &m.result else { continue };
        for (a, b) in &r.games {
            let (mine, theirs) = if team == Some(Team::A) { (*a, *b) } else { (*b, *a) };
            s.points += mine as u32;
            deuce |= mine > 21 && mine > theirs;
        }
        three |= *w && r.games.len() == 3;
        if let (true, Some(t), Some(me)) = (*w, &m.teams, m.elo.get(who)) {
            let foes = if team == Some(Team::A) { &t.b } else { &t.a };
            upset |= !foes.is_empty() && foes.iter().all(|f| m.elo.get(f).is_some_and(|l| l.before >= me.before + 50));
        }
    }
    s.streak = run;
    s.recent = list.iter().rev().map(|x| x.1).collect();
    s.medals = vec![
        ("check", "Khai màn", "Thắng trận đầu tiên", s.wins >= 1),
        ("fire", "Bùng cháy", "Thắng 3 trận liên tiếp", s.best >= 3),
        ("star", "Bất bại", "Thắng 5 trận liên tiếp", s.best >= 5),
        ("swap", "Ngược dòng", "Thắng một trận 3 ván", three),
        ("shield", "Thần kinh thép", "Thắng một ván quá 21 điểm", deuce),
        ("crown", "Lật kèo", "Thắng đối thủ hơn 50 ELO", upset),
        ("trophy", "Chăm chỉ", "Đánh 10 trận", s.total() >= 10),
        ("play", "Lão làng", "Đánh 50 trận", s.total() >= 50),
    ];
    s
}

/// Dải 5 trận gần nhất: T = thắng, B = bại.
#[component]
pub fn Form(recent: Vec<bool>) -> Element {
    rsx! {
        div { class: "form",
            for (i, w) in recent.iter().take(5).rev().enumerate() {
                span { key: "{i}", class: if *w { "w" } else { "l" }, title: if *w { "Thắng" } else { "Bại" }, if *w { "T" } else { "B" } }
            }
        }
    }
}

/// Xác suất thắng của đội A theo ELO hiện tại (%), chỉ để tham khảo trước trận.
pub fn odds(st: &State, m: &Match) -> Option<i32> {
    let t = m.teams.as_ref()?;
    let rules = rating::Ruleset::v1();
    let avg = |v: &[AccountId]| v.iter().map(|p| st.head(p, m.kind, &rules).rating).sum::<i32>().div_euclid(v.len().max(1) as i32);
    Some((rating::expected_bp(avg(&t.a), avg(&t.b)) + 50) / 100)
}

// ───────────────────────── Biểu đồ ─────────────────────────

/// ELO qua từng trận (một đường, có chấm chạm để xem số).
#[component]
pub fn EloChart(points: Vec<i32>) -> Element {
    let mut sel = use_signal(|| None::<usize>);
    if points.len() < 2 {
        return rsx! {};
    }
    let (lo, hi) = (*points.iter().min().unwrap(), *points.iter().max().unwrap());
    let (lo, hi) = (lo - 10, hi + 10);
    let n = points.len();
    let xy: Vec<(f32, f32)> = points
        .iter()
        .enumerate()
        .map(|(i, v)| (10.0 + 300.0 * i as f32 / (n - 1) as f32, 100.0 - 84.0 * (v - lo) as f32 / (hi - lo) as f32))
        .collect();
    let line = xy.iter().map(|(x, y)| format!("{x:.1},{y:.1}")).collect::<Vec<_>>().join(" ");
    let cur = sel().filter(|i| *i < n).unwrap_or(n - 1);
    let step = 300.0 / (n - 1) as f32;
    let label = if cur == 0 { "Khởi đầu".to_string() } else { format!("Trận gần đây {}", if cur + 1 == n { "nhất".into() } else { format!("thứ {}", n - cur) }) };
    rsx! {
        div { class: "chart",
            div { class: "row spread small", span { class: "muted", "{label}" } b { class: "num", "{points[cur]}" } }
            svg { view_box: "0 0 320 112", role: "img", "aria-label": "ELO từ {points[0]} đến {points[n - 1]} qua {n - 1} trận",
                path { class: "grid", d: "M10 16H310M10 58H310M10 100H310" }
                polyline { class: "eloline", points: "{line}" }
                path { class: "cross", d: "M{xy[cur].0:.1} 10V104" }
                circle { class: "elodot", cx: "{xy[cur].0}", cy: "{xy[cur].1}", r: "5" }
                for (i, (x, _)) in xy.iter().enumerate() {
                    rect { key: "{i}", x: "{x - step / 2.0}", y: "0", width: "{step}", height: "112", fill: "transparent",
                        onclick: move |_| sel.set(Some(i)), onmouseenter: move |_| sel.set(Some(i)) }
                }
            }
        }
    }
}

/// Diễn biến trận từ danh sách pha cầu: mỗi ván một biểu đồ cách biệt điểm, kèm số liệu.
#[component]
pub fn MatchFlow(m: Rc<Match>) -> Element {
    let st = (ctx().st)();
    let mut game = use_signal(|| 0usize);
    let (Some(t), Some(r)) = (&m.teams, &m.result) else { return rsx! {} };
    let Some(rallies) = r.rallies.as_ref().filter(|r| !r.is_empty()) else { return rsx! {} };
    let setup = Setup { format: m.format, first_server: t.first_server, first_server_player: t.server_player, first_receiver_player: t.receiver_player };
    let Ok(mut b) = Scoreboard::new(setup) else { return rsx! {} };
    // Cách biệt (A − B) sau mỗi pha, tách theo ván.
    let mut games: Vec<Vec<(i32, i32)>> = vec![vec![(0, 0)]];
    let (mut run, mut last) = ((0u32, 0u32), None);
    let (mut best, mut lead) = ((0u32, 0u32), (0i32, 0i32));
    for w in rallies {
        let done = b.state().finished_games.len();
        let Ok(s) = b.point(*w) else { break };
        let score = if s.finished_games.len() > done { s.finished_games[done] } else { s.score };
        let (x, y) = (score.0 as i32, score.1 as i32);
        games.last_mut().unwrap().push((x, y));
        lead = (lead.0.max(x - y), lead.1.max(y - x));
        if last != Some(*w) { run = (0, 0) }
        if *w == Team::A { run.0 += 1 } else { run.1 += 1 }
        best = (best.0.max(run.0), best.1.max(run.1));
        last = Some(*w);
        if s.finished_games.len() > done && s.winner.is_none() {
            games.push(vec![(0, 0)]);
        }
    }
    let total = (rallies.iter().filter(|w| **w == Team::A).count(), rallies.iter().filter(|w| **w == Team::B).count());
    let cur = game().min(games.len() - 1);
    let g = &games[cur];
    // Chia chiều cao theo mức dẫn thật của mỗi bên để không chừa nửa biểu đồ trống.
    let up = g.iter().map(|(a, b)| a - b).max().unwrap_or(0).max(0) as f32;
    let down = g.iter().map(|(a, b)| b - a).max().unwrap_or(0).max(0) as f32;
    let unit = 84.0 / (up + down).max(4.0);
    let zero = 8.0 + up * unit;
    let w = 300.0 / (g.len() - 1).max(1) as f32;
    let (na, nb) = (fmt::names(&st, &t.a), fmt::names(&st, &t.b));
    let end = g[g.len() - 1];
    rsx! {
        h2 { "Diễn biến trận" }
        div { class: "card",
            if games.len() > 1 {
                div { class: "seg",
                    for i in 0..games.len() {
                        button { key: "{i}", class: if cur == i { "on" } else { "" }, onclick: move |_| game.set(i), "Ván {i + 1}" }
                    }
                }
            }
            div { class: "legend",
                span { i { class: "ka" } "{na} dẫn" }
                span { i { class: "kb" } "{nb} dẫn" }
                b { class: "num", "{end.0}-{end.1}" }
            }
            svg { class: "flow", view_box: "0 0 320 104", role: "img", "aria-label": "Cách biệt điểm từng pha, ván {cur + 1}, kết thúc {end.0}-{end.1}",
                for (i, (a, b)) in g.iter().enumerate().skip(1) {
                    {
                        let d = (a - b) as f32;
                        let h = d.abs() * unit;
                        let y = if d > 0.0 { zero - 1.0 - h } else { zero + 1.0 };
                        let x = 10.0 + (i - 1) as f32 * w;
                        rsx! {
                            rect { key: "{i}", class: if d > 0.0 { "fa" } else { "fb" }, x: "{x:.1}", y: "{y:.1}", width: "{(w - 2.0).max(1.0):.1}", height: "{h:.1}", rx: "1.500",
                                title { "Pha {i}: {a}-{b}" } }
                        }
                    }
                }
                path { class: "grid", d: "M10 {zero:.1}H310" }
            }
            table { class: "compare",
                tr { td { class: "num", "{total.0}" } th { "Tổng điểm" } td { class: "num", "{total.1}" } }
                tr { td { class: "num", "{best.0}" } th { "Chuỗi điểm dài nhất" } td { class: "num", "{best.1}" } }
                tr { td { class: "num", "{lead.0}" } th { "Dẫn xa nhất" } td { class: "num", "{lead.1}" } }
            }
        }
    }
}

// ───────────────────────── Thẻ người chơi ─────────────────────────

/// Dòng người chơi trong danh sách: bấm để mở hồ sơ.
#[component]
pub fn PlayerRow(p: AccountId, sub: Element, children: Element) -> Element {
    let c = ctx();
    let st = (c.st)();
    let full = st.display(&p);
    let (name, tag) = full.rsplit_once('#').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((full.clone(), String::new()));
    rsx! {
        div { class: "item prow",
            crate::card::Bg { k: backend::banner(&st, &p) }
            button { class: "who", onclick: move |_| c.go(Screen::Player(p)),
                Who { p, size: 42 }
                span { class: "grow",
                    span { class: "nm", "{name}" small { "#{tag}" } }
                    span { class: "muted small sub", {sub} }
                }
            }
            {children}
        }
    }
}

#[cfg(test)]
mod tests {
    /// Gradient từ ba đoạn màu trở lên làm sập máy ảo Android (xem đầu style.css): cả bộ CSS không được có.
    #[test]
    fn gradients_have_at_most_two_segments() {
        let css = [include_str!("style.css"), include_str!("css/match.css"), include_str!("css/social.css")].concat();
        for (i, key) in css.match_indices("linear-gradient(").chain(css.match_indices("radial-gradient(")) {
            // Tách các tham số ở ngoài cùng, bỏ qua dấu phẩy trong rgba(), color-mix().
            let (mut depth, mut parts) = (0, vec![String::new()]);
            for ch in css[i + key.len()..].chars() {
                match ch {
                    ')' if depth == 0 => break,
                    ',' if depth == 0 => { parts.push(String::new()); continue }
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ => {}
                }
                parts.last_mut().unwrap().push(ch);
            }
            let first = parts[0].trim();
            if first.contains("deg") || ["to ", "circle", "ellipse", "at "].iter().any(|k| first.starts_with(k)) { parts.remove(0); }
            // Vị trí ghi sau màu; điểm đầu khác 0 và điểm cuối khác 100% thì trình duyệt tự thêm một đoạn.
            let pos = |s: &str| s.split_whitespace().last().filter(|w| w.starts_with(|c: char| c.is_ascii_digit()) && w.ends_with('%')).map(str::to_owned);
            let extra = pos(&parts[0]).is_some_and(|p| p != "0%") as usize + pos(parts.last().unwrap()).is_some_and(|p| p != "100%") as usize;
            assert!(parts.len() - 1 + extra <= 2, "gradient quá hai đoạn: {}", parts.join(","));
        }
    }
}
