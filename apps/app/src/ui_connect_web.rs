//! Bản web: nối hai điện thoại bằng QR. Máy 1 hiện mã → máy 2 quét, hiện mã trả lời → máy 1 quét.

use crate::{Ctx, ctx, net, sleep};
use dioxus::prelude::*;
use std::time::Duration;

const CAM: &str = "bm-cam";

#[derive(Clone, PartialEq)]
enum Step {
    Idle,
    Busy(&'static str),
    /// Máy 1: đang hiện mã mời.
    Offer(net::Pending, String),
    /// Quét mã. Có `Pending` = máy 1 quét mã trả lời; không có = máy 2 quét mã mời.
    Scan(Option<net::Pending>),
    /// Máy 2: đang hiện mã trả lời, chờ máy 1 quét.
    Answer(String),
}

/// Toàn cục để đổi tab giữa chừng không làm mất bước đang chờ.
static STEP: GlobalSignal<Step> = Signal::global(|| Step::Idle);

fn set(s: Step) {
    *STEP.write() = s;
}

#[component]
pub fn InstallHint() -> Element {
    if !net::bm_needs_install() {
        return rsx! {};
    }
    rsx! {
        div { class: "card", style: "border-color:var(--warn)",
            b { "📲 Cài lên màn hình chính trước" }
            p { class: "small", "Trong Safari: bấm nút Chia sẻ (ô vuông có mũi tên lên) → “Thêm vào MH chính”, rồi mở app từ biểu tượng mới. " b { "Hãy đăng nhập trong app đó" } ", vì dữ liệu ở tab Safari không chuyển sang và Safari có thể tự xoá sau 7 ngày không dùng." }
        }
    }
}

#[component]
fn Qr(code: String) -> Element {
    let svg = qrcode::QrCode::with_error_correction_level(code.as_bytes(), qrcode::EcLevel::L)
        .map(|q| q.render::<qrcode::render::svg::Color>().min_dimensions(300, 300).build())
        .unwrap_or_default();
    rsx! { div { class: "qr", dangerous_inner_html: "{svg}" } }
}

/// Dán mã thay cho quét (camera hỏng, hoặc gửi mã qua tin nhắn).
#[component]
fn Paste(on: EventHandler<String>) -> Element {
    let mut text = use_signal(String::new);
    rsx! {
        details {
            summary { class: "muted small", "Không quét được? Dán mã" }
            div { class: "row",
                input { value: "{text}", placeholder: "BM1…", oninput: move |e| text.set(e.value()) }
                button { onclick: move |_| on.call(text()), "Dùng mã" }
            }
        }
    }
}

#[component]
fn Copy(code: String) -> Element {
    let c = ctx();
    rsx! {
        button { class: "ghost small", onclick: move |_| {
            let code = code.clone();
            spawn(async move { c.say(if net::bm_copy(&code).await.is_ok() { "Đã chép mã" } else { "Không chép được mã" }) });
        }, "📋 Chép mã" }
    }
}

fn connected(c: Ctx, p: net::Pending, initiator: bool) {
    net::run(p, initiator);
    net::bm_camera_off();
    set(Step::Idle);
    c.say("✅ Đã kết nối. Để cả hai app mở, mọi thay đổi tự đồng bộ.");
}

fn fail(c: Ctx, e: anyhow::Error) {
    net::bm_camera_off();
    set(Step::Idle);
    c.say(format!("{e:#}"));
}

async fn invite(c: Ctx) {
    set(Step::Busy("Đang tạo mã…"));
    let _ = net::bm_camera().await; // từ chối camera vẫn dùng được bằng cách dán mã
    match net::invite().await {
        Ok((p, code)) => set(Step::Offer(p, code)),
        Err(e) => fail(c, e),
    }
}

async fn got_code(c: Ctx, pending: Option<net::Pending>, code: String) {
    match pending {
        Some(p) => {
            set(Step::Busy("Đang kết nối…"));
            let r = async {
                net::complete(&p, &code).await?;
                p.ready().await
            };
            match r.await {
                Ok(()) => connected(c, p, true),
                Err(e) => fail(c, e),
            }
        }
        None => {
            set(Step::Busy("Đang tạo mã trả lời…"));
            match net::reply(&code).await {
                Ok((p, answer)) => {
                    set(Step::Answer(answer.clone()));
                    let r = p.ready().await;
                    // Người dùng đã bấm Huỷ thì bỏ qua.
                    if STEP() != Step::Answer(answer) {
                        return p.cancel();
                    }
                    match r {
                        Ok(()) => connected(c, p, false),
                        Err(e) => fail(c, e),
                    }
                }
                Err(e) => fail(c, e),
            }
        }
    }
}

fn decode(frame: &wasm_bindgen::JsValue) -> Option<String> {
    let a = js_sys::Array::from(frame);
    let (w, h) = (a.get(0).as_f64()? as usize, a.get(1).as_f64()? as usize);
    let px = js_sys::Uint8Array::new(&a.get(2)).to_vec();
    let r = rxing::helpers::detect_in_luma(px, w as u32, h as u32, Some(rxing::BarcodeFormat::QR_CODE)).ok()?;
    Some(r.getText().to_string()).filter(|s| s.starts_with("BM1"))
}

#[component]
fn Scanner(on: EventHandler<String>) -> Element {
    let mut error = use_signal(|| false);
    use_future(move || async move {
        if net::bm_camera().await.is_err() {
            error.set(true);
            return;
        }
        loop {
            net::bm_show(CAM).await;
            let f = net::bm_frame(CAM);
            if !f.is_null()
                && let Some(code) = decode(&f)
            {
                on.call(code);
                return;
            }
            sleep(Duration::from_millis(150)).await;
        }
    });
    rsx! {
        if error() {
            p { class: "small", style: "color:var(--bad)", "Không mở được camera. Hãy cho phép camera, hoặc dán mã bên dưới." }
        } else {
            video { id: CAM, class: "cam", autoplay: true, muted: true, "playsinline": "true" }
        }
        Paste { on }
    }
}

#[component]
pub fn Connect() -> Element {
    let c = ctx();
    use_drop(net::bm_camera_off);
    let cancel = rsx! {
        button { class: "big", onclick: move |_| {
            if let Step::Offer(p, _) | Step::Scan(Some(p)) = STEP() { p.cancel(); }
            net::bm_camera_off();
            set(Step::Idle);
        }, "Huỷ" }
    };
    rsx! {
        div { class: "card",
            match STEP() {
                Step::Idle => rsx! {
                    p { class: "small", "Hai máy cùng WiFi. Một máy hiện mã, máy kia quét, rồi quét ngược lại." }
                    button { class: "primary big", onclick: move |_| { spawn(invite(c)); }, "🔗 Kết nối: hiện mã (máy 1)" }
                    button { class: "big", onclick: move |_| set(Step::Scan(None)), "📷 Quét mã của bạn (máy 2)" }
                    p { class: "muted small", "Đánh đôi: để một máy làm máy 1 và nối lần lượt với 3 máy kia." }
                },
                Step::Busy(t) => rsx! { p { "{t}" } {cancel} },
                Step::Offer(p, code) => rsx! {
                    b { "Bước 1: đưa mã này cho máy 2 quét" }
                    Qr { code: code.clone() }
                    Copy { code }
                    button { class: "primary big", onclick: move |_| set(Step::Scan(Some(p.clone()))), "Bước 2: quét mã trả lời trên máy 2" }
                    {cancel}
                },
                Step::Scan(p) => rsx! {
                    b { if p.is_some() { "Quét mã trả lời trên máy 2" } else { "Quét mã mời trên máy 1" } }
                    Scanner { on: move |code| { dioxus::core::spawn_forever(got_code(c, p.clone(), code)); } }
                    {cancel}
                },
                Step::Answer(code) => rsx! {
                    b { "Đưa mã này cho máy 1 quét" }
                    Qr { code: code.clone() }
                    Copy { code }
                    p { class: "muted small", "Đang chờ máy 1…" }
                    {cancel}
                },
            }
        }
    }
}
