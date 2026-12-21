//! Danh tính: khoá gốc tài khoản (từ 12 từ khôi phục) + khoá thiết bị.
//! Xem docs/LOCAL_FIRST.md 10.1.

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// Khoá công khai 32 byte, hiển thị dạng hex.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PubKey(pub [u8; 32]);

/// ID người chơi = khoá công khai gốc của tài khoản. Không đổi suốt đời.
pub type AccountId = PubKey;
/// ID thiết bị = khoá công khai của thiết bị.
pub type DeviceId = PubKey;

impl PubKey {
    pub fn to_hex(&self) -> String {
        hex::encode(self.0)
    }
    pub fn from_hex(s: &str) -> Option<Self> {
        let v = hex::decode(s).ok()?;
        Some(Self(v.try_into().ok()?))
    }
    /// TAG 4 ký tự (base32, không có ký tự dễ nhầm) sinh từ khoá công khai.
    pub fn tag(&self) -> String {
        let h = blake3::hash(&self.0);
        let spec = {
            let mut s = data_encoding::Specification::new();
            s.symbols.push_str("23456789ABCDEFGHJKLMNPQRSTUVWXYZ");
            s.encoding().expect("bảng ký tự hợp lệ")
        };
        spec.encode(&h.as_bytes()[..5])[..4].to_string()
    }
    pub fn short(&self) -> String {
        self.to_hex()[..8].to_string()
    }
    pub fn verify(&self, msg: &[u8], sig: &[u8; 64]) -> bool {
        match VerifyingKey::from_bytes(&self.0) {
            Ok(vk) => vk.verify(msg, &Signature::from_bytes(sig)).is_ok(),
            Err(_) => false,
        }
    }
}

impl fmt::Debug for PubKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.short())
    }
}
impl fmt::Display for PubKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_hex())
    }
}
impl Serialize for PubKey {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_hex())
    }
}
impl<'de> Deserialize<'de> for PubKey {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        PubKey::from_hex(&s).ok_or_else(|| serde::de::Error::custom("khoá công khai không hợp lệ"))
    }
}

/// Chữ ký 64 byte, hiển thị hex.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Sig(pub [u8; 64]);

impl fmt::Debug for Sig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}…", &hex::encode(self.0)[..8])
    }
}
impl Serialize for Sig {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&hex::encode(self.0))
    }
}
impl<'de> Deserialize<'de> for Sig {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        let v = hex::decode(&s).map_err(serde::de::Error::custom)?;
        Ok(Sig(v.try_into().map_err(|_| {
            serde::de::Error::custom("chữ ký phải 64 byte")
        })?))
    }
}

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).expect("không lấy được số ngẫu nhiên từ hệ điều hành");
    b
}

/// Một cặp khoá ký.
#[derive(Clone)]
pub struct Keypair(SigningKey);

impl Keypair {
    pub fn generate() -> Self {
        Self(SigningKey::from_bytes(&random_bytes::<32>()))
    }
    pub fn from_secret(secret: [u8; 32]) -> Self {
        Self(SigningKey::from_bytes(&secret))
    }
    pub fn secret(&self) -> [u8; 32] {
        self.0.to_bytes()
    }
    pub fn public(&self) -> PubKey {
        PubKey(self.0.verifying_key().to_bytes())
    }
    pub fn sign(&self, msg: &[u8]) -> Sig {
        Sig(self.0.sign(msg).to_bytes())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdentityError {
    BadPhrase,
}

impl fmt::Display for IdentityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "mã khôi phục không hợp lệ (cần đúng 12 từ tiếng Anh theo chuẩn BIP-39)"
        )
    }
}
impl std::error::Error for IdentityError {}

/// Mã khôi phục 12 từ → khoá gốc. Cùng 12 từ luôn ra cùng khoá.
pub fn root_from_phrase(phrase: &str) -> Result<Keypair, IdentityError> {
    let m =
        bip39::Mnemonic::parse_normalized(phrase.trim()).map_err(|_| IdentityError::BadPhrase)?;
    if m.word_count() != 12 {
        return Err(IdentityError::BadPhrase);
    }
    let seed = m.to_seed("");
    let key = blake3::derive_key("badminton-ai root key v1", &seed);
    Ok(Keypair::from_secret(key))
}

pub fn new_phrase() -> String {
    bip39::Mnemonic::from_entropy(&random_bytes::<16>())
        .expect("16 byte = 12 từ")
        .to_string()
}

/// Danh tính lưu trên một thiết bị.
#[derive(Clone)]
pub struct Identity {
    pub root: Keypair,
    pub device: Keypair,
}

impl Identity {
    pub fn account(&self) -> AccountId {
        self.root.public()
    }
    pub fn device_id(&self) -> DeviceId {
        self.device.public()
    }
}

/// `Tên#TAG`
pub fn display_name(name: &str, id: &AccountId) -> String {
    format!("{name}#{}", id.tag())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phrase_is_deterministic_and_validated() {
        let p = new_phrase();
        assert_eq!(p.split_whitespace().count(), 12);
        let a = root_from_phrase(&p).unwrap();
        let b = root_from_phrase(&format!("  {p} ")).unwrap();
        assert_eq!(a.public(), b.public());
        assert!(root_from_phrase("hello world").is_err());
        let other = root_from_phrase(&new_phrase()).unwrap();
        assert_ne!(a.public(), other.public());
    }

    #[test]
    fn sign_verify_and_tag() {
        let k = Keypair::generate();
        let s = k.sign(b"abc");
        assert!(k.public().verify(b"abc", &s.0));
        assert!(!k.public().verify(b"abd", &s.0));
        let t = k.public().tag();
        assert_eq!(t.len(), 4);
        assert!(t.chars().all(|c| c.is_ascii_alphanumeric()
            && c != '0'
            && c != 'O'
            && c != '1'
            && c != 'I'));
        let j = serde_json::to_string(&k.public()).unwrap();
        assert_eq!(serde_json::from_str::<PubKey>(&j).unwrap(), k.public());
    }
}
