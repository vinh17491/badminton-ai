//! Phần không có giao diện: kho dữ liệu, danh tính, phát sự kiện, máy trạng thái hoạt động.
//! Dùng biến toàn cục vì luồng mạng và giao diện cùng truy cập.

use anyhow::{Result, anyhow};
use badminton_core::activity::Controller;
use badminton_core::event::{Body, Event};
use badminton_core::identity::{AccountId, Identity};
use badminton_core::state::State;
use std::collections::BTreeSet;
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
    // Trình duyệt không có thư mục; `temp_dir()` ở đó còn làm app sập.
    if crate::WEB {
        return PathBuf::from("trong trình duyệt (IndexedDB)");
    }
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

#[cfg(target_arch = "wasm32")]
pub async fn init_web() -> Result<()> {
    let mut s = Store::open_web().await?;
    upgrade_group(&mut s)?;
    *IDENT.lock().unwrap() = s.identity()?;
    let _ = STORE.set(Mutex::new(s));
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn init() -> Result<()> {
    if STORE.get().is_some() {
        return Ok(());
    }
    let mut s = Store::open(&data_dir())?;
    upgrade_group(&mut s)?;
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
    let label = if crate::WEB { "Trình duyệt" } else if cfg!(any(target_os = "android", target_os = "ios")) { "Điện thoại" } else { "Máy tính" };
    let id = store().create_identity(phrase, name, avatar, label)?;
    *IDENT.lock().unwrap() = Some(id.clone());
    bump();
    Ok(id)
}

/// Gói tài khoản tạo sẵn (đã mã hoá) — tạo bằng `make_group`, xem docs/LOCAL_FIRST.md 10.1.
const GROUP: &str = include_str!("group.json");

/// Đăng nhập tài khoản tạo sẵn bằng tên + mật khẩu. Kèm luôn hồ sơ và bạn bè của cả nhóm.
pub fn login(name: &str, password: &str) -> Result<Identity> {
    if identity().is_some() {
        return Err(anyhow!("máy này đã có tài khoản"));
    }
    let pack: badminton_core::group::Pack = serde_json::from_str(GROUP)?;
    let l = pack.login(name, password).ok_or_else(|| anyhow!("Sai tên hoặc mật khẩu"))?;
    {
        // Nạp trước khi tạo danh tính để số thứ tự của khoá gốc nối tiếp gói.
        let mut s = store();
        for e in &l.events {
            s.insert(e)?;
        }
        save_group(&mut s, &l)?;
    }
    create_account(Some(&l.phrase), "", "")
}

fn save_group(s: &mut Store, l: &badminton_core::group::Login) -> Result<()> {
    s.kv_set("group_admins", &serde_json::to_string(&l.admins)?)?;
    s.kv_set("group_banners", &serde_json::to_string(&l.banners)?)?;
    s.kv_set("group_net", &l.net)?;
    let members: BTreeSet<AccountId> = l.events.iter().filter(|e| matches!(e.body(), Body::AccountCreated { .. })).map(|e| e.author()).collect();
    s.kv_set("group_members", &serde_json::to_string(&members)?)?;
    // Có thêm người thì những trận trước đây bị bỏ qua có thể nhận được: đọc lại các trạm từ đầu.
    for u in sync::relay::RELAYS {
        s.kv_del(&format!("relay:{u}"))?;
    }
    s.kv_set("group_pack", &group_tag())
}

/// Khoá kênh tự đồng bộ và danh sách thành viên; `None` nếu tài khoản không thuộc nhóm tạo sẵn.
pub fn group_channel() -> Option<(String, Vec<AccountId>)> {
    let s = store();
    let net = s.kv_get("group_net").ok()??;
    let members = serde_json::from_str(&s.kv_get("group_members").ok()??).ok()?;
    (!net.is_empty()).then_some((net, members))
}

fn group_tag() -> String {
    blake3::hash(GROUP.as_bytes()).to_hex()[..16].to_string()
}

/// App có gói nhóm mới (thêm người, ảnh nền) thì máy đã đăng nhập tự nhận, không phải đăng nhập lại.
fn upgrade_group(s: &mut Store) -> Result<()> {
    let tag = group_tag();
    let Some(phrase) = s.recovery_phrase()? else { return Ok(()) };
    if s.kv_get("group_pack")?.as_deref() == Some(tag.as_str()) {
        return Ok(());
    }
    let pack: badminton_core::group::Pack = serde_json::from_str(GROUP)?;
    match pack.reopen(&phrase) {
        Some(l) => {
            for e in &l.events {
                s.insert(e)?;
            }
            save_group(s, &l)
        }
        None => s.kv_set("group_pack", &tag), // tài khoản ngoài nhóm
    }
}

/// Khoá ảnh nền của một người: tự chọn > mặc định của nhóm > sân đấu.
pub fn banner(st: &State, id: &AccountId) -> String {
    if let Some(a) = st.accounts.get(id).filter(|a| !a.card.banner.is_empty()) {
        return a.card.banner.clone();
    }
    let v = store().kv_get("group_banners").ok().flatten().unwrap_or_default();
    let all: Vec<(AccountId, String)> = serde_json::from_str(&v).unwrap_or_default();
    all.into_iter().find(|b| b.0 == *id).map(|b| b.1).unwrap_or_else(|| "arena".into())
}

/// Admin của nhóm tạo sẵn. Chỉ là vai trò hiển thị: KHÔNG có quyền sửa trận của người khác.
pub fn is_admin(id: &AccountId) -> bool {
    let v = store().kv_get("group_admins").ok().flatten().unwrap_or_default();
    serde_json::from_str::<Vec<AccountId>>(&v).unwrap_or_default().contains(id)
}

/// Ký và lưu một sự kiện của mình.
pub fn emit(body: Body) -> Result<Event> {
    let id = identity().ok_or_else(|| anyhow!("chưa có tài khoản"))?;
    // Mở sẵn màn sửa rồi bấm sau khi hết hạn: báo rõ, thay vì ghi một lệnh mà máy nào cũng bỏ qua.
    if let Body::ResultRevised { match_id, .. } | Body::MatchCancelled { match_id } = &body
        && build_state().matches.get(match_id).is_some_and(|m| !m.can_fix(now_ms()))
    {
        return Err(anyhow!("Đã quá 24 giờ, tỷ số đã khoá"));
    }
    let e = store().append(&id, body)?;
    bump();
    crate::net::kick();
    Ok(e)
}

pub fn build_state() -> State {
    store().state().unwrap_or_default()
}

pub fn now_ms() -> u64 {
    badminton_core::event::now_ms()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn accounts_file() -> String {
        std::env::var("ACCOUNTS").unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-accounts.local.json").into())
    }

    /// Đăng nhập thật qua đúng đường app dùng. Cần `test-accounts.local.json` (không có trong git):
    /// `LOGIN_AS=<tên> BADMINTON_DATA=<thư mục trống> cargo test -p badminton-app -- --ignored group_login`
    #[test]
    #[ignore = "cần file mật khẩu chỉ có ở máy chủ dự án"]
    fn group_login() {
        let path = accounts_file();
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let name = std::env::var("LOGIN_AS").expect("đặt LOGIN_AS");
        assert!(std::env::var("BADMINTON_DATA").is_ok(), "phải dùng thư mục dữ liệu riêng");
        let pw = v["password"].as_str().unwrap();
        let members = v["members"].as_array().unwrap();
        let expect = members.iter().find(|m| m["name"] == name.as_str()).expect("tên có trong file");

        init().unwrap();
        assert!(login(&name, "sai-mat-khau").is_err());
        assert!(identity().is_none(), "sai mật khẩu không được tạo tài khoản");
        let me = login(&name, pw).unwrap().account();
        let st = build_state();
        assert_eq!(st.rejected, 0);
        assert_eq!(st.name(&me), name);
        assert_eq!(st.friends_of(&me).len(), members.len() - 1);
        assert_eq!(banner(&st, &me), expect["banner"].as_str().unwrap());
        assert_eq!(is_admin(&me), expect["admin"].as_bool().unwrap());
        assert_eq!(st.accounts.keys().filter(|id| is_admin(id)).count(), 1);
        assert_eq!(group_channel().expect("có kênh đồng bộ").1.len(), members.len());
    }

    /// Máy đã đăng nhập từ gói cũ mở app mới: giữ tài khoản, tự có thêm người và ảnh nền.
    /// `LOGIN_AS=<tên> BADMINTON_DATA=<dữ liệu tạo bằng gói cũ> cargo test -p badminton-app -- --ignored group_upgrade`
    #[test]
    #[ignore = "cần dữ liệu của bản app cũ"]
    fn group_upgrade() {
        let path = accounts_file();
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let name = std::env::var("LOGIN_AS").expect("đặt LOGIN_AS");
        let members = v["members"].as_array().unwrap();
        init().unwrap();
        let me = identity().expect("vẫn đang đăng nhập").account();
        let st = build_state();
        assert_eq!((st.rejected, st.name(&me)), (0, name));
        assert_eq!(group_channel().expect("có kênh đồng bộ").1.len(), members.len());
        assert_eq!(st.friends_of(&me).len(), members.len() - 1);
        for m in members {
            let id = st.accounts.keys().find(|id| st.name(id) == m["name"].as_str().unwrap()).expect("có đủ người");
            assert_eq!(banner(&st, id), m["banner"].as_str().unwrap());
        }
    }
}
