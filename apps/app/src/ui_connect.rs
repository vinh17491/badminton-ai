//! Kết nối thủ công bằng IP (máy tính, Android, iOS). Bản web dùng `ui_connect_web`.

use crate::{ctx, net};
use dioxus::prelude::*;

#[component]
pub fn InstallHint() -> Element {
    rsx! {}
}

#[component]
pub fn Connect() -> Element {
    let c = ctx();
    let port = net::shared().port;
    let mut manual = use_signal(String::new);
    rsx! {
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
