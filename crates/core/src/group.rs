//! Nhóm tài khoản tạo sẵn, đăng nhập bằng tên + mật khẩu — KHÔNG cần server.
//!
//! Tên + mật khẩu → Argon2id → 12 từ khôi phục (khoá gốc) + khoá mở gói. Cùng tên và mật khẩu
//! thì máy nào cũng ra cùng tài khoản. Gói (`Pack`) chứa hồ sơ, quan hệ bạn bè đã ký sẵn và danh
//! sách admin, được mã hoá: repo công khai không lộ tên ai, và sai mật khẩu thì không mở được
//! (nên gõ nhầm không vô tình tạo ra tài khoản lạ).

use crate::event::{Body, Event, Unsigned};
use crate::identity::{self, AccountId, Keypair};
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use serde::{Deserialize, Serialize};

/// Dữ liệu công khai đóng kèm app.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Pack {
    /// Khoá nhóm, mã hoá riêng cho từng thành viên.
    slots: Vec<String>,
    /// `Content` mã hoá bằng khoá nhóm.
    content: String,
    /// Khoá nhóm mã hoá bằng khoá suy từ 12 từ: máy ĐÃ đăng nhập mở được gói mới mà không hỏi mật khẩu.
    #[serde(default)]
    roots: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Content {
    admins: Vec<AccountId>,
    events: Vec<Event>,
    /// Ảnh nền mặc định của từng người (người đó tự đổi được).
    #[serde(default)]
    banners: Vec<(AccountId, String)>,
    /// Khoá kênh tự đồng bộ qua Internet (hex, D24). Giữ nguyên khi mở rộng gói.
    #[serde(default)]
    net: String,
}

pub struct Member<'a> {
    pub banner: &'a str,
    pub name: &'a str,
    pub avatar: &'a str,
    pub password: &'a str,
    pub admin: bool,
}

pub struct Login {
    pub phrase: String,
    pub admins: Vec<AccountId>,
    pub events: Vec<Event>,
    pub banners: Vec<(AccountId, String)>,
    pub net: String,
}

/// Bỏ dấu, chữ thường, gộp khoảng trắng: "Gia  Bảo" = "gia bao".
pub fn normalize(name: &str) -> String {
    let s: String = name
        .to_lowercase()
        .chars()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(|c| match c {
            'à' | 'á' | 'ả' | 'ã' | 'ạ' | 'ă' | 'ằ' | 'ắ' | 'ẳ' | 'ẵ' | 'ặ' | 'â' | 'ầ' | 'ấ' | 'ẩ' | 'ẫ' | 'ậ' => 'a',
            'è' | 'é' | 'ẻ' | 'ẽ' | 'ẹ' | 'ê' | 'ề' | 'ế' | 'ể' | 'ễ' | 'ệ' => 'e',
            'ì' | 'í' | 'ỉ' | 'ĩ' | 'ị' => 'i',
            'ò' | 'ó' | 'ỏ' | 'õ' | 'ọ' | 'ô' | 'ồ' | 'ố' | 'ổ' | 'ỗ' | 'ộ' | 'ơ' | 'ờ' | 'ớ' | 'ở' | 'ỡ' | 'ợ' => 'o',
            'ù' | 'ú' | 'ủ' | 'ũ' | 'ụ' | 'ư' | 'ừ' | 'ứ' | 'ử' | 'ữ' | 'ự' => 'u',
            'ỳ' | 'ý' | 'ỷ' | 'ỹ' | 'ỵ' => 'y',
            'đ' => 'd',
            c => c,
        })
        .collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// (12 từ, khoá mở gói).
fn derive(name: &str, password: &str) -> (String, [u8; 32]) {
    let params = argon2::Params::new(64 * 1024, 3, 1, Some(48)).expect("tham số Argon2 hợp lệ");
    let a = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
    let salt = blake3::derive_key("badminton-ai group login salt v1", normalize(name).as_bytes());
    let mut out = [0u8; 48];
    a.hash_password_into(password.as_bytes(), &salt, &mut out).expect("Argon2 chạy được");
    let phrase = bip39::Mnemonic::from_entropy(&out[..16]).expect("16 byte = 12 từ").to_string();
    (phrase, out[16..].try_into().expect("32 byte"))
}

fn root_key(phrase: &str) -> [u8; 32] {
    blake3::derive_key("badminton-ai group pack for logged-in device v1", phrase.as_bytes())
}

fn seal(key: &[u8; 32], plain: &[u8]) -> String {
    let nonce = identity::random_bytes::<12>();
    let c = ChaCha20Poly1305::new(&Key::from(*key)).encrypt(&Nonce::from(nonce), plain).expect("mã hoá được");
    hex::encode([&nonce[..], &c].concat())
}

fn open(key: &[u8; 32], sealed: &str) -> Option<Vec<u8>> {
    let b = hex::decode(sealed).ok()?;
    let (n, c) = b.split_at_checked(12)?;
    let n: [u8; 12] = n.try_into().ok()?;
    ChaCha20Poly1305::new(&Key::from(*key)).decrypt(&Nonce::from(n), c).ok()
}

impl Pack {
    /// Tạo gói: mọi thành viên có hồ sơ và là bạn của nhau. `time_ms` là giờ ghi trong sự kiện.
    pub fn create(members: &[Member], time_ms: u64) -> Pack {
        Self::extend(None, members, time_ms)
    }

    /// Thêm người vào gói cũ. Sự kiện cũ giữ nguyên (không đè tên/ảnh người chơi đã tự đổi),
    /// chỉ ký thêm hồ sơ của người mới và các cặp bạn bè còn thiếu. ID mọi người không đổi.
    pub fn extend(old: Option<&Pack>, members: &[Member], time_ms: u64) -> Pack {
        let keys: Vec<(Keypair, [u8; 32], String)> = members
            .iter()
            .map(|m| {
                let (phrase, wrap) = derive(m.name, m.password);
                (identity::root_from_phrase(&phrase).expect("12 từ hợp lệ"), wrap, phrase)
            })
            .collect();
        let (mut events, net) = old
            .and_then(|p| members.iter().find_map(|m| p.login(m.name, m.password)))
            .map(|l| (l.events, l.net))
            .unwrap_or_default();
        let net = if net.is_empty() { hex::encode(identity::random_bytes::<32>()) } else { net };
        let created = |evs: &[Event], who| evs.iter().any(|e| e.author() == who && matches!(e.body(), Body::AccountCreated { .. }));
        let linked = |evs: &[Event], a, b| evs.iter().any(|e| matches!(e.body(), Body::FriendRequested { to } if (e.author(), *to) == (a, b) || (e.author(), *to) == (b, a)));
        let mut add = Vec::new();
        for (i, (root, ..)) in keys.iter().enumerate() {
            let me = root.public();
            if !created(&events, me) {
                add.push((i, Body::AccountCreated { name: members[i].name.into(), avatar: members[i].avatar.into() }));
            }
            for (j, (other, ..)) in keys.iter().enumerate().skip(i + 1) {
                if !linked(&events, me, other.public()) {
                    add.push((i, Body::FriendRequested { to: other.public() }));
                    add.push((j, Body::FriendAccepted { from: me }));
                }
            }
        }
        for (i, body) in add {
            let root = &keys[i].0;
            let me = root.public();
            let seq = events.iter().filter(|e| e.data.signer == me).map(|e| e.data.seq).max().unwrap_or(0) + 1;
            events.push(Event::sign(Unsigned { author: me, signer: me, seq, time_ms, body }, root));
        }
        let admins = keys.iter().zip(members).filter(|(_, m)| m.admin).map(|(k, _)| k.0.public()).collect();
        let banners = keys.iter().zip(members).filter(|(_, m)| !m.banner.is_empty()).map(|(k, m)| (k.0.public(), m.banner.into())).collect();
        let group = identity::random_bytes::<32>();
        let content = serde_json::to_vec(&Content { admins, events, banners, net }).expect("tuần tự hoá được");
        Pack {
            slots: keys.iter().map(|k| seal(&k.1, &group)).collect(),
            roots: keys.iter().map(|k| seal(&root_key(&k.2), &group)).collect(),
            content: seal(&group, &content),
        }
    }

    /// `None` nếu sai tên hoặc mật khẩu.
    pub fn login(&self, name: &str, password: &str) -> Option<Login> {
        let (phrase, wrap) = derive(name, password);
        self.unlock(&self.slots, &wrap, phrase)
    }

    /// Mở gói bằng 12 từ của máy đã đăng nhập. `None` nếu tài khoản không thuộc nhóm.
    pub fn reopen(&self, phrase: &str) -> Option<Login> {
        self.unlock(&self.roots, &root_key(phrase), phrase.into())
    }

    fn unlock(&self, slots: &[String], key: &[u8; 32], phrase: String) -> Option<Login> {
        let group: [u8; 32] = slots.iter().find_map(|s| open(key, s))?.try_into().ok()?;
        let c: Content = serde_json::from_slice(&open(&group, &self.content)?).ok()?;
        Some(Login { phrase, admins: c.admins, events: c.events, banners: c.banners, net: c.net })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::State;

    #[test]
    fn login_friends_admin_and_wrong_password() {
        let m = |name, admin| Member { name, avatar: "🏸", password: "mat-khau-thu", admin, banner: "" };
        let pack = Pack::create(&[m("Minh", true), m("Gia Bảo", false), m("Đào", false)], 1000);
        let json = serde_json::to_string(&pack).unwrap();
        assert!(!json.contains("Minh"), "gói công khai không được lộ tên");

        let a = pack.login("minh", "mat-khau-thu").unwrap();
        let b = pack.login("  gia BAO ", "mat-khau-thu").unwrap();
        let (ida, idb) = (
            identity::root_from_phrase(&a.phrase).unwrap().public(),
            identity::root_from_phrase(&b.phrase).unwrap().public(),
        );
        assert_ne!(ida, idb);
        assert_eq!(a.admins, vec![ida]);
        let s = State::build(a.events.iter());
        assert_eq!(s.rejected, 0);
        assert_eq!(s.accounts.len(), 3);
        assert_eq!(s.name(&idb), "Gia Bảo");
        for id in s.accounts.keys() {
            assert_eq!(s.friends_of(id).len(), 2);
        }
        assert!(pack.login("Minh", "sai").is_none());
        assert!(pack.login("Lạ", "mat-khau-thu").is_none());
    }

    #[test]
    fn extend_keeps_old_accounts_and_adds_new_friends() {
        let m = |name, banner| Member { name, avatar: "🏸", password: "mat-khau-thu", admin: false, banner };
        let old = Pack::create(&[m("Minh", ""), m("Đào", "")], 1000);
        let new = Pack::extend(Some(&old), &[m("Minh", "lindan"), m("Đào", ""), m("Lan", "gade")], 2000);
        let (before, after) = (old.login("Minh", "mat-khau-thu").unwrap(), new.login("Minh", "mat-khau-thu").unwrap());
        assert_eq!(before.phrase, after.phrase, "ID không đổi");
        assert_eq!((before.net.len(), &before.net), (64, &after.net), "khoá kênh đồng bộ không đổi");
        assert!(before.events.iter().all(|e| after.events.contains(e)), "sự kiện cũ giữ nguyên");
        let again = new.reopen(&before.phrase).unwrap();
        assert_eq!(again.events, after.events);
        assert_eq!(again.banners.len(), 2);
        assert!(new.reopen("sai").is_none());
        let s = State::build(after.events.iter());
        assert_eq!((s.rejected, s.accounts.len()), (0, 3));
        assert!(s.accounts.keys().all(|id| s.friends_of(id).len() == 2));
        // Gói không đổi thành viên thì không sinh sự kiện mới.
        let same = Pack::extend(Some(&new), &[m("Minh", ""), m("Đào", ""), m("Lan", "")], 3000);
        assert_eq!(same.login("Lan", "mat-khau-thu").unwrap().events, after.events);
    }

    #[test]
    fn normalize_vietnamese() {
        assert_eq!(normalize(" Gia   BẢO "), "gia bao");
        assert_eq!(normalize("Đào"), "dao");
        assert_eq!(normalize("Tu\u{301}"), "tu"); // dấu tổ hợp rời
    }
}
