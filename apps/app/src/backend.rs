//! Phần không có giao diện: kho dữ liệu, danh tính, phát sự kiện, máy trạng thái hoạt động.
//! Dùng biến toàn cục vì luồng mạng và giao diện cùng truy cập.

use anyhow::{Result, anyhow};
use badminton_core::activity::Controller;
use badminton_core::event::{Body, Event};
use badminton_core::identity::Identity;
use badminton_core::state::State;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use store::Store;

static STORE: OnceLock<Mutex<Store>> = OnceLock::new();
static IDENT: Mutex<Option<Identity>> = Mutex::new(None);
static ACTIVITY: Mutex<Option<Controller>> = Mutex::new(None);
/// Tăng mỗi khi dữ liệu đổi (kể cả do đồng bộ) — giao diện theo dõi để vẽ lại.
pub static CHANGED: AtomicU64 = AtomicU64::new(0);

pub fn data_dir() -> PathBuf {
    if let Ok(d) = std::env::var("BADMINTON_DATA") {
        return PathBuf::from(d);
    }
    #[cfg(target_os = "android")]
    {
        return PathBuf::from("/data/data/dev.badmintonai.app/files");
    }
    #[cfg(target_os = "ios")]
    {
        if let Some(h) = std::env::var_os("HOME") {
            return PathBuf::from(h).join("Documents").join("badminton-ai");
        }
    }
    #[allow(unreachable_code)]
    dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("badminton-ai")
}

pub fn init() -> Result<()> {
    if STORE.get().is_some() {
        return Ok(());
    }
    let s = Store::open(&data_dir())?;
    *IDENT.lock().unwrap() = s.identity()?;
    let _ = STORE.set(Mutex::new(s));
    Ok(())
}

pub fn store() -> MutexGuard<'static, Store> {
    STORE.get().expect("init() trước").lock().unwrap_or_else(|e| e.into_inner())
}

pub fn identity() -> Option<Identity> {
    IDENT.lock().unwrap().clone()
}

pub fn activity() -> MutexGuard<'static, Option<Controller>> {
    let mut g = ACTIVITY.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() {
        *g = Some(Controller::default());
    }
    g
}

pub fn bump() {
    CHANGED.fetch_add(1, Ordering::SeqCst);
}

pub fn create_account(phrase: Option<&str>, name: &str, avatar: &str) -> Result<Identity> {
    let label = if cfg!(any(target_os = "android", target_os = "ios")) { "Điện thoại" } else { "Máy tính" };
    let id = store().create_identity(phrase, name, avatar, label)?;
    *IDENT.lock().unwrap() = Some(id.clone());
    bump();
    Ok(id)
}

/// Ký và lưu một sự kiện của mình.
pub fn emit(body: Body) -> Result<Event> {
    let id = identity().ok_or_else(|| anyhow!("chưa có tài khoản"))?;
    let e = store().append(&id, body)?;
    bump();
    crate::net::kick();
    Ok(e)
}

pub fn build_state() -> State {
    let evs = store().events().unwrap_or_default();
    State::build(evs.iter())
}

pub fn now_ms() -> u64 {
    badminton_core::event::now_ms()
}
