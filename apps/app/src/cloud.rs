//! Tự đồng bộ qua Internet cho nhóm tạo sẵn (D24): nối các trạm, đưa sự kiện mới lên, nhận về.
//! Kết nối do trình duyệt/webview giữ (`relay.js`), nên chỉ chạy khi app đang mở.

use crate::backend::{self, bump};
use badminton_core::event::Event;
use badminton_core::identity::AccountId;
use badminton_core::state::State;
use dioxus::prelude::*;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, MutexGuard};
use sync::relay::{Keys, RELAYS, Relay};

/// Tình trạng để giao diện hiện cho người dùng.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Status {
    /// Tài khoản thuộc nhóm tạo sẵn, có kênh đồng bộ.
    pub on: bool,
    pub ready: usize,
    /// Giờ (giây) bắt đầu không nối được trạm nào.
    pub lost_at: u64,
    /// Số sự kiện chưa trạm nào giữ.
    pub waiting: usize,
}

static STATUS: Mutex<Status> = Mutex::new(Status { on: false, ready: 0, lost_at: 0, waiting: 0 });
static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn status_mut() -> MutexGuard<'static, Status> {
    STATUS.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn status() -> Status {
    *status_mut()
}

/// Tình trạng từng trạm, cho mục Đồng bộ trong Hồ sơ.
pub fn lines() -> Vec<String> {
    LOG.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Những gì cả nhóm được xem. Việc riêng với người ngoài nhóm (ví dụ lời kết bạn) không đưa lên.
fn offer(me: &AccountId, members: &[AccountId]) -> Vec<Event> {
    let all = backend::store().events().unwrap_or_default();
    let st = State::build(all.iter());
    all.into_iter().filter(|e| members.iter().any(|m| m != me && sync::visible_to(&st, e, m))).collect()
}

#[component]
pub fn Cloud() -> Element {
    use_future(|| async {
        let Some(me) = backend::identity().map(|i| i.account()) else { return };
        let Some((secret, members)) = backend::group_channel() else { return };
        let Ok(keys) = Keys::new(&secret) else { return };
        {
            let mut s = status_mut();
            s.on = true;
            s.lost_at = backend::now_ms() / 1000;
        }
        let slot = |i: usize| format!("relay:{}", RELAYS[i]);
        let mut hubs: Vec<Relay> = (0..RELAYS.len()).map(|i| Relay::new(backend::store().kv_get(&slot(i)).ok().flatten().as_deref())).collect();
        // Mỗi máy chờ một khoảng khác nhau trước khi gửi hộ dữ liệu của người khác.
        let wait = 15 + me.0[0] as u64 % 45;
        let mut js = document::eval(include_str!("relay.js"));
        if js.send(RELAYS).is_err() {
            return;
        }
        let mut mine = offer(&me, &members);
        let mut seen = backend::CHANGED.load(Ordering::SeqCst);
        let mut dirty = vec![false; hubs.len()];
        while let Ok((i, what, data)) = js.recv::<(usize, String, String)>().await {
            if i >= hubs.len() {
                continue;
            }
            let now = backend::now_ms() / 1000;
            let mut out: Vec<(usize, String)> = Vec::new();
            match what.as_str() {
                "open" => out.extend(hubs[i].open(&keys, now).into_iter().map(|f| (i, f))),
                "close" => hubs[i].close(),
                "msg" => {
                    let (evs, more) = hubs[i].receive(&keys, &data, now);
                    out.extend(more.into_iter().map(|f| (i, f)));
                    dirty[i] = true;
                    let new = if evs.is_empty() { 0 } else { sync::accept(&mut backend::store(), &me, evs).unwrap_or(0) };
                    if new > 0 {
                        bump();
                    }
                }
                _ => {
                    // Mỗi giây: có gì mới thì gửi, rồi ghi lại phần đã nhớ.
                    let c = backend::CHANGED.load(Ordering::SeqCst);
                    if c != seen {
                        seen = c;
                        mine = offer(&me, &members);
                    }
                    for (i, h) in hubs.iter_mut().enumerate() {
                        out.extend(h.push(&keys, &mine, &me, now, wait).map(|f| (i, f)));
                        if std::mem::take(&mut dirty[i]) {
                            let _ = backend::store().kv_set(&slot(i), &h.save());
                        }
                    }
                    let mut s = status_mut();
                    s.ready = hubs.iter().filter(|h| h.ready()).count();
                    if s.ready > 0 {
                        s.lost_at = now;
                    }
                    s.waiting = mine.iter().filter(|e| e.author() == me && !hubs.iter().any(|h| h.has(&e.id))).count();
                    *LOG.lock().unwrap_or_else(|e| e.into_inner()) = hubs
                        .iter()
                        .zip(RELAYS)
                        .map(|(h, u)| {
                            let u = u.trim_start_matches("wss://");
                            match &h.error {
                                Some(e) => format!("{u}: {e}"),
                                None => format!("{u}: {}", if h.ready() { "đang nối" } else { "chưa nối được" }),
                            }
                        })
                        .collect();
                }
            }
            for f in out {
                if js.send(f).is_err() {
                    return;
                }
            }
        }
    });
    rsx! {}
}

/// Trạng thái cho icon đồng bộ: (lớp CSS `ok`/`busy`/`off`, chữ hiện khi bấm).
pub fn label(lan: usize) -> (&'static str, String) {
    let s = status();
    if s.on {
        return match (s.ready, s.waiting) {
            // Mới rớt vài giây (vừa mở lại app) thì chưa vội báo mất mạng.
            (0, _) if backend::now_ms() / 1000 < s.lost_at + 8 => ("busy", "Đang nối".into()),
            (0, 0) => ("off", "Chờ mạng".into()),
            (0, _) => ("off", "Chờ mạng để gửi".into()),
            (_, 0) => ("ok", "Đã đồng bộ".into()),
            _ => ("busy", "Đang gửi".into()),
        };
    }
    if lan > 0 { ("ok", format!("Đang nối {lan} máy")) } else { ("off", "Chưa nối máy nào".into()) }
}
