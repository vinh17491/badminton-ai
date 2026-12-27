//! Luồng mạng chạy nền khi app mở: nghe kết nối đến, chào hỏi trong WiFi, tự đồng bộ với
//! máy xung quanh. Mỗi phiên chỉ trao đổi dữ liệu bên kia được phép xem (crate `sync`).

use crate::backend::{self, bump};
use std::collections::{BTreeMap, VecDeque};
use std::net::{SocketAddr, TcpListener};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use sync::discovery;

#[derive(Debug, Clone)]
pub struct Peer {
    pub account: String,
    #[allow(dead_code)]
    pub device: String,
    pub name: String,
    pub addr: SocketAddr,
    pub last_seen: Instant,
    pub last_sync: Option<(Instant, Result<String, String>)>,
}

#[derive(Debug, Default)]
pub struct Shared {
    pub port: u16,
    pub peers: BTreeMap<String, Peer>,
    pub log: VecDeque<String>,
    pub manual: Vec<SocketAddr>,
    pub error: Option<String>,
}

/// Máy im lặng quá số giây này coi như đã đi.
pub const ALIVE_S: u64 = 15;

static SHARED: OnceLock<Mutex<Shared>> = OnceLock::new();
static STARTED: AtomicBool = AtomicBool::new(false);
static KICK: AtomicBool = AtomicBool::new(false);

pub fn shared() -> std::sync::MutexGuard<'static, Shared> {
    SHARED.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

struct Global;

impl sync::StoreAccess for Global {
    fn with<R>(&self, f: impl FnOnce(&mut store::Store) -> R) -> R {
        f(&mut backend::store())
    }
}

fn log(msg: String) {
    let mut s = shared();
    s.log.push_front(msg);
    s.log.truncate(30);
}

/// Yêu cầu đồng bộ sớm (sau khi mình vừa tạo sự kiện mới).
pub fn kick() {
    KICK.store(true, Ordering::SeqCst);
}

pub fn add_manual(addr: SocketAddr) {
    shared().manual.push(addr);
    kick();
}

/// Bắt đầu các luồng mạng (gọi một lần, sau khi có tài khoản).
pub fn start() {
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    #[cfg(target_os = "android")]
    if let Err(e) = android::acquire_multicast_lock() {
        shared().log.push_back(format!("Không giữ được multicast lock (có thể không tự thấy máy khác): {e}"));
    }
    let listener = match TcpListener::bind("0.0.0.0:0") {
        Ok(l) => l,
        Err(e) => {
            shared().error = Some(format!("Không mở được cổng mạng: {e}"));
            return;
        }
    };
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    shared().port = port;

    // 1) Kết nối đến.
    std::thread::spawn(move || {
        for conn in listener.incoming() {
            let Ok(tcp) = conn else { continue };
            let Some(me) = backend::identity() else { continue };
            let from = tcp.peer_addr().ok();
            let r = sync::serve_shared(tcp, &Global, &me);
            report(from, r);
        }
    });

    // 2) Nghe lời chào trong WiFi.
    std::thread::spawn(|| {
        let sock = match discovery::listener() {
            Ok(s) => s,
            Err(e) => {
                shared().error = Some(format!("Không nghe được mạng nội bộ: {e}"));
                return;
            }
        };
        loop {
            if let Some((a, addr)) = discovery::receive(&sock) {
                let mine = backend::identity().map(|i| i.device_id().to_hex());
                if Some(&a.device) == mine.as_ref() {
                    continue;
                }
                let mut s = shared();
                let entry = s.peers.entry(a.device.clone()).or_insert_with(|| Peer {
                    account: a.account.clone(),
                    device: a.device.clone(),
                    name: a.name.clone(),
                    addr,
                    last_seen: Instant::now(),
                    last_sync: None,
                });
                entry.name = a.name;
                entry.addr = addr;
                entry.last_seen = Instant::now();
            }
        }
    });

    // 3) Chào hỏi + tự đồng bộ định kỳ.
    std::thread::spawn(move || {
        let mut last_announce = Instant::now() - Duration::from_secs(60);
        loop {
            std::thread::sleep(Duration::from_millis(500));
            let Some(me) = backend::identity() else { continue };
            if last_announce.elapsed() > Duration::from_secs(3) {
                let st = backend::build_state();
                let a = discovery::Announce::new(
                    me.account().to_hex(),
                    me.device_id().to_hex(),
                    st.display(&me.account()),
                    port,
                );
                let _ = discovery::announce(&a);
                last_announce = Instant::now();
            }
            let kicked = KICK.swap(false, Ordering::SeqCst);
            let targets: Vec<SocketAddr> = {
                let s = shared();
                let mut v: Vec<SocketAddr> = s
                    .peers
                    .values()
                    .filter(|p| p.last_seen.elapsed() < Duration::from_secs(15))
                    .filter(|p| kicked || p.last_sync.as_ref().is_none_or(|(t, _)| t.elapsed() > Duration::from_secs(20)))
                    .map(|p| p.addr)
                    .collect();
                if kicked {
                    v.extend(s.manual.iter().copied());
                }
                v
            };
            for addr in targets {
                let r = sync::sync_shared(addr, &Global, &me);
                report(Some(addr), r);
            }
        }
    });
}

fn report(from: Option<SocketAddr>, r: anyhow::Result<sync::Report>) {
    let text = match &r {
        Ok(rep) => format!(
            "nhận {} · gửi {} sự kiện, nhận {} · gửi {} ảnh",
            rep.received_events, rep.sent_events, rep.received_blobs, rep.sent_blobs
        ),
        Err(e) => format!("lỗi: {e:#}"),
    };
    if let Ok(rep) = &r
        && (rep.received_events > 0 || rep.received_blobs > 0)
    {
        bump();
    }
    let who = from.map(|a| a.to_string()).unwrap_or_default();
    {
        let mut s = shared();
        if let Some(addr) = from {
            for p in s.peers.values_mut() {
                if p.addr == addr || p.addr.ip() == addr.ip() && r.as_ref().ok().and_then(|x| x.peer).is_some_and(|a| a.to_hex() == p.account) {
                    p.last_sync = Some((Instant::now(), r.as_ref().map(|_| text.clone()).map_err(|e| e.to_string())));
                }
            }
        }
    }
    log(format!("{who}: {text}"));
}

/// Android lọc gói broadcast/multicast trong WiFi để tiết kiệm pin, trừ khi app giữ
/// `WifiManager.MulticastLock`. Không có nó, các máy Android không tự thấy nhau.
#[cfg(target_os = "android")]
mod android {
    use jni::JavaVM;
    use jni::objects::{JObject, JValue};

    pub fn acquire_multicast_lock() -> Result<(), String> {
        let ctx = ndk_context::android_context();
        let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) }.map_err(|e| e.to_string())?;
        let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
        let activity = unsafe { JObject::from_raw(ctx.context().cast()) };
        let run = |env: &mut jni::JNIEnv| -> jni::errors::Result<()> {
            let app = env.call_method(&activity, "getApplicationContext", "()Landroid/content/Context;", &[])?.l()?;
            let name = env.new_string("wifi")?;
            let wifi = env
                .call_method(&app, "getSystemService", "(Ljava/lang/String;)Ljava/lang/Object;", &[JValue::Object(&name)])?
                .l()?;
            let tag = env.new_string("badminton-ai")?;
            let lock = env
                .call_method(
                    &wifi,
                    "createMulticastLock",
                    "(Ljava/lang/String;)Landroid/net/wifi/WifiManager$MulticastLock;",
                    &[JValue::Object(&tag)],
                )?
                .l()?;
            env.call_method(&lock, "acquire", "()V", &[])?;
            // Giữ khoá suốt đời app.
            std::mem::forget(env.new_global_ref(lock)?);
            Ok(())
        };
        let r = run(&mut env);
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
        r.map_err(|e| e.to_string())
    }
}
