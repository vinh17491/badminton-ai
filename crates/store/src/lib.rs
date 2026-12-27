//! Lưu trữ trên máy: nhật ký sự kiện + danh tính, ảnh (địa chỉ theo nội dung BLAKE3), video gốc
//! của chủ trận (KHÔNG đồng bộ).
//! - Máy tính / Android / iOS: SQLite + thư mục (`native`).
//! - Bản web: bộ nhớ + IndexedDB của trình duyệt (`web`). Không lưu video.

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(not(target_arch = "wasm32"))]
pub use native::Store;
#[cfg(target_arch = "wasm32")]
pub use web::Store;

use anyhow::{Result, bail};
use badminton_core::event::{self, Body, Event};
use badminton_core::identity::{self, Identity, Keypair};

/// Phần chung, không phụ thuộc nơi lưu.
impl Store {
    /// Danh tính của máy này, nếu đã tạo tài khoản.
    pub fn identity(&self) -> Result<Option<Identity>> {
        let Some((phrase, dev)) = self.raw_identity()? else { return Ok(None) };
        let root = identity::root_from_phrase(&phrase)?;
        let secret: [u8; 32] = hex::decode(dev)?.try_into().map_err(|_| anyhow::anyhow!("khoá thiết bị hỏng"))?;
        Ok(Some(Identity { root, device: Keypair::from_secret(secret) }))
    }

    pub fn recovery_phrase(&self) -> Result<Option<String>> {
        Ok(self.raw_identity()?.map(|r| r.0))
    }

    /// Tạo tài khoản mới (hoặc khôi phục bằng 12 từ) trên máy này. Sinh khoá thiết bị mới và
    /// ghi các sự kiện AccountCreated (chỉ khi tạo mới) + DeviceAdded.
    pub fn create_identity(&mut self, phrase: Option<&str>, name: &str, avatar: &str, device_label: &str) -> Result<Identity> {
        if self.identity()?.is_some() {
            bail!("máy này đã có tài khoản");
        }
        let restoring = phrase.is_some();
        let phrase = match phrase {
            Some(p) => p.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase(),
            None => identity::new_phrase(),
        };
        let root = identity::root_from_phrase(&phrase)?;
        let device = Keypair::generate();
        let id = Identity { root, device };
        self.set_raw_identity(&phrase, &hex::encode(id.device.secret()))?;
        if !restoring {
            self.append(&id, Body::AccountCreated { name: name.into(), avatar: avatar.into() })?;
        }
        self.append(&id, Body::DeviceAdded { device: id.device_id(), label: device_label.into() })?;
        if restoring && !name.trim().is_empty() {
            // Không biết tên cũ cho tới khi đồng bộ; chỉ đặt tên nếu người dùng nhập.
            self.append(&id, Body::ProfileUpdated { name: name.into(), avatar: avatar.into(), card: None })?;
        }
        Ok(id)
    }

    /// Tạo, ký và lưu một sự kiện của chính mình.
    pub fn append(&mut self, id: &Identity, body: Body) -> Result<Event> {
        let root_only = matches!(body, Body::DeviceAdded { .. } | Body::DeviceRevoked { .. } | Body::AccountCreated { .. });
        let signer = if root_only { id.account() } else { id.device_id() };
        let seq = self.next_seq(&signer.to_hex())?;
        let e = event::make(id, seq, body);
        self.insert(&e)?;
        Ok(e)
    }

    /// Lưu sự kiện nhận từ máy khác. Trả `true` nếu là sự kiện mới. Sai chữ ký → lỗi.
    pub fn insert(&mut self, e: &Event) -> Result<bool> {
        if !e.verify() {
            bail!("sự kiện {} sai chữ ký", &e.id[..8.min(e.id.len())]);
        }
        self.put_event(e)
    }

    /// Lưu blob nhận từ máy khác: chỉ nhận nếu nội dung khớp hash.
    pub fn put_blob_checked(&mut self, hash: &str, bytes: &[u8]) -> Result<()> {
        if blake3::hash(bytes).to_hex().as_str() != hash {
            bail!("ảnh nhận được không khớp mã băm");
        }
        self.put_blob(bytes)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use badminton_core::state::State;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("badminton-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn identity_events_and_restore() {
        let d = tmp("id");
        let mut s = Store::open(&d).unwrap();
        assert!(s.identity().unwrap().is_none());
        let id = s.create_identity(None, "Minh", "🏸", "laptop").unwrap();
        assert!(s.create_identity(None, "X", "", "").is_err());
        s.append(&id, Body::ProfileUpdated { name: "Minh 2".into(), avatar: "🔥".into(), card: None }).unwrap();
        drop(s);
        let s = Store::open(&d).unwrap();
        let id2 = s.identity().unwrap().unwrap();
        assert_eq!(id2.account(), id.account());
        let st = State::build(s.events().unwrap().iter());
        assert_eq!(st.name(&id.account()), "Minh 2");

        // Khôi phục trên máy khác bằng 12 từ → cùng tài khoản, khoá thiết bị khác.
        let phrase = s.recovery_phrase().unwrap().unwrap();
        let d2 = tmp("restore");
        let mut s2 = Store::open(&d2).unwrap();
        let r = s2.create_identity(Some(&phrase.to_uppercase()), "", "", "phone").unwrap();
        assert_eq!(r.account(), id.account());
        assert_ne!(r.device_id(), id.device_id());
        // Gộp nhật ký hai máy → cả hai thiết bị hợp lệ.
        for e in s.events().unwrap() {
            s2.insert(&e).unwrap();
        }
        let st = State::build(s2.events().unwrap().iter());
        assert_eq!(st.rejected, 0);
        assert_eq!(st.accounts[&id.account()].devices.len(), 2);
    }

    #[test]
    fn blobs_are_content_addressed() {
        let mut s = Store::open(&tmp("blob")).unwrap();
        let h = s.put_blob(b"hello").unwrap();
        assert!(s.has_blob(&h));
        assert_eq!(s.get_blob(&h).unwrap(), b"hello");
        assert!(s.put_blob_checked(&h, b"evil").is_err());
        assert!(!s.has_blob("../../etc"));
    }
}
