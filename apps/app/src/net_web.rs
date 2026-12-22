//! Mạng cho bản web: trình duyệt không dò được máy trong WiFi, nên hai máy nối nhau bằng QR
//! (WebRTC, xem `rtc.js`). Nối xong thì giữ phiên mở, có gì mới là đồng bộ ngay.

use crate::backend::{self, bump};
use anyhow::{Result, anyhow};
use std::cell::Cell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use wasm_bindgen::prelude::*;
use web_time::Instant;

#[wasm_bindgen(module = "/src/rtc.js")]
extern "C" {
    #[wasm_bindgen(js_name = BmLink)]
    pub type JsLink;
    #[wasm_bindgen(constructor, js_class = "BmLink")]
    fn new() -> JsLink;
    #[wasm_bindgen(method, catch)]
    async fn offer(this: &JsLink) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(method, catch)]
    async fn answer(this: &JsLink, code: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(method, catch)]
    async fn finish(this: &JsLink, code: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(method, catch)]
    async fn ready(this: &JsLink) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(method, catch)]
    async fn send(this: &JsLink, data: js_sys::Uint8Array) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(method, catch)]
    async fn recv(this: &JsLink) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(method)]
    fn close(this: &JsLink);

    #[wasm_bindgen(catch)]
    pub async fn bm_camera() -> Result<JsValue, JsValue>;
    pub async fn bm_show(id: &str);
    pub fn bm_frame(id: &str) -> JsValue;
    pub fn bm_camera_off();
    #[wasm_bindgen(catch)]
    pub async fn bm_copy(t: &str) -> Result<JsValue, JsValue>;
    pub fn bm_needs_install() -> bool;
    fn bm_awake();
}

fn js_err(e: JsValue) -> anyhow::Error {
    anyhow!("{}", e.dyn_ref::<js_sys::Error>().map(|e| String::from(e.message())).unwrap_or_else(|| format!("{e:?}")))
}

#[derive(Debug, Clone)]
pub struct Peer {
    pub account: String,
    pub name: String,
    pub last_seen: Instant,
}

#[derive(Debug, Default)]
pub struct Shared {
    pub port: u16,
    pub peers: BTreeMap<String, Peer>,
    pub log: VecDeque<String>,
    pub error: Option<String>,
}

/// Trên web máy bị gỡ khỏi danh sách ngay khi mất kết nối.
pub const ALIVE_S: u64 = u64::MAX;

static SHARED: OnceLock<Mutex<Shared>> = OnceLock::new();

pub fn shared() -> std::sync::MutexGuard<'static, Shared> {
    SHARED.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

fn log(msg: String) {
    let mut s = shared();
    s.log.push_front(msg);
    s.log.truncate(30);
}

pub fn start() {}
/// Không cần: phiên đang mở tự thấy bộ đếm thay đổi.
pub fn kick() {}

/// Một kết nối đang thiết lập (đang chờ quét mã).
#[derive(Clone)]
pub struct Pending(Rc<JsLink>);

impl PartialEq for Pending {
    fn eq(&self, o: &Self) -> bool {
        Rc::ptr_eq(&self.0, &o.0)
    }
}

impl Pending {
    pub fn cancel(&self) {
        self.0.close();
    }
    pub async fn ready(&self) -> Result<()> {
        self.0.ready().await.map_err(js_err)?;
        Ok(())
    }
}

/// Máy 1: tạo mã mời.
pub async fn invite() -> Result<(Pending, String)> {
    let l = JsLink::new();
    let code = l.offer().await.map_err(js_err)?.as_string().unwrap_or_default();
    Ok((Pending(Rc::new(l)), code))
}

/// Máy 2: nhận mã mời, tạo mã trả lời.
pub async fn reply(code: &str) -> Result<(Pending, String)> {
    let l = JsLink::new();
    let code = l.answer(code).await.map_err(js_err)?.as_string().unwrap_or_default();
    Ok((Pending(Rc::new(l)), code))
}

/// Máy 1: nhận mã trả lời.
pub async fn complete(p: &Pending, code: &str) -> Result<()> {
    p.0.finish(code).await.map_err(js_err)?;
    Ok(())
}

struct Rtc(Rc<JsLink>);

impl sync::Link for Rtc {
    async fn send(&mut self, frame: &[u8]) -> Result<()> {
        self.0.send(js_sys::Uint8Array::from(frame)).await.map_err(js_err)?;
        Ok(())
    }
    async fn recv(&mut self) -> Result<Vec<u8>> {
        Ok(js_sys::Uint8Array::new(&self.0.recv().await.map_err(js_err)?).to_vec())
    }
}

struct Global;

impl sync::StoreAccess for Global {
    fn with<R>(&self, f: impl FnOnce(&mut store::Store) -> R) -> R {
        f(&mut backend::store())
    }
}

/// Chạy đồng bộ trên kết nối đã mở, tới khi mất kết nối.
pub fn run(p: Pending, initiator: bool) {
    let Some(me) = backend::identity() else { return };
    bm_awake();
    thread_local!(static NEXT: Cell<u64> = const { Cell::new(0) });
    let key = NEXT.replace(NEXT.get() + 1).to_string();
    wasm_bindgen_futures::spawn_local(async move {
        let k = key.clone();
        let report = move |r: &sync::Report| {
            if let Some(a) = r.peer {
                let name = backend::build_state().display(&a);
                shared().peers.insert(k.clone(), Peer { account: a.to_hex(), name: name.clone(), last_seen: Instant::now() });
                log(format!(
                    "{name}: nhận {} · gửi {} sự kiện, nhận {} · gửi {} ảnh",
                    r.received_events, r.sent_events, r.received_blobs, r.sent_blobs
                ));
            }
            if r.received_events > 0 || r.received_blobs > 0 {
                bump();
            }
        };
        let r = sync::session(
            Rtc(p.0.clone()),
            &Global,
            &me,
            initiator,
            || backend::CHANGED.load(Ordering::SeqCst),
            report,
            async || crate::sleep(Duration::from_millis(1000)).await,
        )
        .await;
        p.cancel();
        let gone = shared().peers.remove(&key).map(|p| p.name).unwrap_or_else(|| "Máy kia".into());
        if let Err(e) = r {
            log(format!("{gone}: {e:#}"));
        }
        bump();
    });
}
