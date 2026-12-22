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
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Content {
    admins: Vec<AccountId>,
    events: Vec<Event>,
}

pub struct Member<'a> {
    pub name: &'a str,
    pub avatar: &'a str,
    pub password: &'a str,
    pub admin: bool,
}

pub struct Login {
    pub phrase: String,
    pub admins: Vec<AccountId>,
    pub events: Vec<Event>,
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
        let keys: Vec<(Keypair, [u8; 32])> = members
            .iter()
            .map(|m| {
                let (phrase, wrap) = derive(m.name, m.password);
                (identity::root_from_phrase(&phrase).expect("12 từ hợp lệ"), wrap)
            })
            .collect();
        let mut events = Vec::new();
        for (i, (root, _)) in keys.iter().enumerate() {
            let me = root.public();
            let mut bodies = vec![Body::AccountCreated { name: members[i].name.into(), avatar: members[i].avatar.into() }];
            for (j, (other, _)) in keys.iter().enumerate() {
                if i < j {
                    bodies.push(Body::FriendRequested { to: other.public() });
                } else if j < i {
                    bodies.push(Body::FriendAccepted { from: other.public() });
                }
            }
            for (n, body) in bodies.into_iter().enumerate() {
                events.push(Event::sign(Unsigned { author: me, signer: me, seq: n as u64 + 1, time_ms, body }, root));
            }
        }
        let admins = keys.iter().zip(members).filter(|(_, m)| m.admin).map(|(k, _)| k.0.public()).collect();
        let group = identity::random_bytes::<32>();
        let content = serde_json::to_vec(&Content { admins, events }).expect("tuần tự hoá được");
        Pack { slots: keys.iter().map(|(_, wrap)| seal(wrap, &group)).collect(), content: seal(&group, &content) }
    }

    /// `None` nếu sai tên hoặc mật khẩu.
    pub fn login(&self, name: &str, password: &str) -> Option<Login> {
        let (phrase, wrap) = derive(name, password);
        let group: [u8; 32] = self.slots.iter().find_map(|s| open(&wrap, s))?.try_into().ok()?;
        let c: Content = serde_json::from_slice(&open(&group, &self.content)?).ok()?;
        Some(Login { phrase, admins: c.admins, events: c.events })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::State;

    #[test]
    fn login_friends_admin_and_wrong_password() {
        let m = |name, admin| Member { name, avatar: "🏸", password: "mat-khau-thu", admin };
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
    fn normalize_vietnamese() {
        assert_eq!(normalize(" Gia   BẢO "), "gia bao");
        assert_eq!(normalize("Đào"), "dao");
        assert_eq!(normalize("Tu\u{301}"), "tu"); // dấu tổ hợp rời
    }
}
