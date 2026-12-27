//! Tự đồng bộ qua Internet cho nhóm tạo sẵn (D24): nối các trạm, đưa sự kiện mới lên, nhận về.
//! Kết nối do trình duyệt/webview giữ (`relay.js`), nên chỉ chạy khi app đang mở.

use crate::backend::{self, bump};
use badminton_core::event::Event;
use badminton_core::identity::AccountId;
use dioxus::prelude::*;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, MutexGuard};
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;
use sync::relay::{Keys, Now, RELAYS, Relay, fits};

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

/// Thứ vừa nhận từ các trạm, chờ cất vào kho.
struct Inbox {
    new: Vec<Event>,
    /// Trận của người chưa phải bạn: giữ lại, kể cả khi tắt app, vì lời kết bạn có thể tới sau.
    held: Vec<Event>,
}

const HELD: &str = "relay_held";

impl Inbox {
    fn load() -> Inbox {
        let held: Vec<Event> = backend::store().kv_get(HELD).ok().flatten().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        Inbox { new: held.clone(), held }
    }

    /// Cất vào kho. `Ok(true)` nếu có gì mới; lỗi nghĩa là máy không ghi được.
    fn store(&mut self, me: &AccountId) -> anyhow::Result<bool> {
        if self.new.is_empty() {
            return Ok(false);
        }
        let mut evs = std::mem::take(&mut self.new);
        evs.extend(self.held.iter().cloned());
        let mut s = backend::store();
        let (n, mut held) = sync::take(&mut s, me, evs, None)?;
        held.sort_by(|a, b| (b.data.time_ms, &b.id).cmp(&(a.data.time_ms, &a.id)));
        held.dedup_by(|a, b| a.id == b.id);
        held.truncate(100);
        if held != self.held {
            s.kv_set(HELD, &serde_json::to_string(&held)?)?;
            self.held = held;
        }
        drop(s);
        if n > 0 {
            bump();
        }
        Ok(n > 0)
    }
}

/// Máy đang không ghi được dữ liệu (hết chỗ).
fn cannot_write() -> bool {
    #[cfg(target_arch = "wasm32")]
    return store::Store::write_error().is_some();
    #[cfg(not(target_arch = "wasm32"))]
    false
}

#[component]
pub fn Cloud() -> Element {
    use_future(|| async {
        let Some(who) = backend::identity() else { return };
        let me = who.account();
        let Some((secret, members)) = backend::group_channel() else { return };
        let Ok(keys) = Keys::new(&secret) else { return };
        {
            let mut s = status_mut();
            s.on = true;
            s.lost_at = backend::now_ms() / 1000;
        }
        let start = Instant::now();
        let clock = || Now { wall: backend::now_ms() / 1000, up: start.elapsed().as_secs() };
        let slot = |i: usize| format!("relay:{}", RELAYS[i]);
        let mut hubs: Vec<Relay> = (0..RELAYS.len()).map(|i| Relay::new(backend::store().kv_get(&slot(i)).ok().flatten().as_deref())).collect();
        // Mỗi máy chờ một khoảng khác nhau trước khi gửi hộ dữ liệu của người khác.
        let wait = 15 + who.device_id().0[0] as u64 % 45;
        let mut js = document::eval(include_str!("relay.js"));
        let list: Vec<(&str, u64)> = RELAYS.into_iter().zip(&hubs).map(|(u, h)| (u, h.resting(clock()))).collect();
        if js.send(list).is_err() {
            return;
        }
        let mut inbox = Inbox::load();
        let offer = || sync::offer(&backend::store(), &me, &members).unwrap_or_default();
        let mut mine = offer();
        let mut seen = backend::CHANGED.load(Ordering::SeqCst);
        let mut dirty = vec![false; hubs.len()];
        while let Ok((i, what, data)) = js.recv::<(usize, String, String)>().await {
            if i >= hubs.len() {
                continue;
            }
            let now = clock();
            let mut out: Vec<(usize, String)> = Vec::new();
            match what.as_str() {
                "open" => out.extend(hubs[i].open(&keys, now).into_iter().map(|f| (i, f))),
                "close" => hubs[i].close(),
                "msg" => {
                    let (evs, more) = hubs[i].receive(&keys, &data, now);
                    out.extend(more.into_iter().map(|f| (i, f)));
                    dirty[i] = true;
                    inbox.new.extend(evs);
                    // Nhận trực tiếp thì cất ngay; đang đọc lịch sử dài thì mỗi giây cất một lần cho nhẹ máy.
                    if hubs[i].ready() && inbox.store(&me).is_err() {
                        hubs.iter_mut().for_each(Relay::forget);
                    }
                }
                _ => {
                    // Mỗi giây: có gì mới thì gửi, rồi ghi lại phần đã nhớ.
                    let fresh = inbox.store(&me).unwrap_or_else(|_| {
                        hubs.iter_mut().for_each(Relay::forget);
                        true
                    });
                    let c = backend::CHANGED.load(Ordering::SeqCst);
                    if c != seen && hubs.iter().any(Relay::ready) {
                        seen = c;
                        mine = offer();
                    }
                    // Chỉ nhớ "đã nhận" khi sự kiện chắc chắn đã nằm trong kho, kẻo lần sau không hỏi lại nữa.
                    let safe = !fresh && !cannot_write();
                    for (i, h) in hubs.iter_mut().enumerate() {
                        out.extend(h.push(&keys, &mine, &who, now, wait).map(|f| (i, f)));
                        out.extend(h.redial().map(|s| (i, format!("!{s}"))));
                        if safe && std::mem::take(&mut dirty[i]) {
                            let _ = backend::store().kv_set(&slot(i), &h.save());
                        }
                    }
                    let mut s = status_mut();
                    s.ready = hubs.iter().filter(|h| h.ready()).count();
                    if s.ready > 0 {
                        s.lost_at = now.wall;
                    }
                    s.waiting = mine.iter().filter(|e| e.author() == me && !hubs.iter().any(|h| h.has(&e.id)) && fits(e)).count();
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
