//! Lưu trữ trên máy: SQLite cho nhật ký sự kiện + danh tính, thư mục `blobs/` cho ảnh
//! (địa chỉ theo nội dung BLAKE3), thư mục `videos/` cho video gốc của chủ trận (KHÔNG đồng bộ).

use anyhow::{Context, Result, bail};
use badminton_core::event::{self, Body, Event};
use badminton_core::identity::{self, Identity, Keypair};
use rusqlite::{Connection, OptionalExtension, params};
use std::path::{Path, PathBuf};

pub struct Store {
    db: Connection,
    dir: PathBuf,
}

impl Store {
    pub fn open(dir: &Path) -> Result<Store> {
        std::fs::create_dir_all(dir.join("blobs"))?;
        std::fs::create_dir_all(dir.join("videos"))?;
        let db = Connection::open(dir.join("app.db")).context("mở app.db")?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS events (
                id TEXT PRIMARY KEY,
                signer TEXT NOT NULL,
                seq INTEGER NOT NULL,
                json TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS events_signer ON events(signer, seq);
             CREATE TABLE IF NOT EXISTS identity (
                k INTEGER PRIMARY KEY CHECK (k = 1),
                phrase TEXT NOT NULL,
                device_secret TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS kv (k TEXT PRIMARY KEY, v TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS local_video (
                match_id TEXT PRIMARY KEY,
                path TEXT NOT NULL
             );",
        )?;
        Ok(Store { db, dir: dir.to_path_buf() })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    // ---------- Danh tính ----------

    /// Danh tính của máy này, nếu đã tạo tài khoản.
    pub fn identity(&self) -> Result<Option<Identity>> {
        let row: Option<(String, String)> = self
            .db
            .query_row("SELECT phrase, device_secret FROM identity WHERE k = 1", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let Some((phrase, dev)) = row else { return Ok(None) };
        let root = identity::root_from_phrase(&phrase)?;
        let secret: [u8; 32] = hex::decode(dev)?.try_into().map_err(|_| anyhow::anyhow!("khoá thiết bị hỏng"))?;
        Ok(Some(Identity { root, device: Keypair::from_secret(secret) }))
    }

    pub fn recovery_phrase(&self) -> Result<Option<String>> {
        Ok(self.db.query_row("SELECT phrase FROM identity WHERE k = 1", [], |r| r.get(0)).optional()?)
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
        self.db.execute(
            "INSERT INTO identity (k, phrase, device_secret) VALUES (1, ?1, ?2)",
            params![phrase, hex::encode(id.device.secret())],
        )?;
        if !restoring {
            self.append(&id, Body::AccountCreated { name: name.into(), avatar: avatar.into() })?;
        }
        self.append(&id, Body::DeviceAdded { device: id.device_id(), label: device_label.into() })?;
        if restoring && !name.trim().is_empty() {
            // Không biết tên cũ cho tới khi đồng bộ; chỉ đặt tên nếu người dùng nhập.
            self.append(&id, Body::ProfileUpdated { name: name.into(), avatar: avatar.into() })?;
        }
        Ok(id)
    }

    // ---------- Sự kiện ----------

    fn next_seq(&self, signer: &str) -> Result<u64> {
        let s: Option<i64> =
            self.db.query_row("SELECT MAX(seq) FROM events WHERE signer = ?1", [signer], |r| r.get(0))?;
        Ok(s.map_or(1, |x| x as u64 + 1))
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
        let n = self.db.execute(
            "INSERT OR IGNORE INTO events (id, signer, seq, json) VALUES (?1, ?2, ?3, ?4)",
            params![e.id, e.data.signer.to_hex(), e.data.seq as i64, serde_json::to_string(e)?],
        )?;
        Ok(n > 0)
    }

    pub fn events(&self) -> Result<Vec<Event>> {
        let mut st = self.db.prepare("SELECT json FROM events")?;
        let rows = st.query_map([], |r| r.get::<_, String>(0))?;
        let mut v = Vec::new();
        for j in rows {
            v.push(serde_json::from_str(&j?)?);
        }
        Ok(v)
    }

    pub fn has_event(&self, id: &str) -> Result<bool> {
        Ok(self.db.query_row("SELECT 1 FROM events WHERE id = ?1", [id], |_| Ok(())).optional()?.is_some())
    }

    pub fn event_count(&self) -> Result<usize> {
        Ok(self.db.query_row("SELECT COUNT(*) FROM events", [], |r| r.get::<_, i64>(0))? as usize)
    }

    // ---------- Ảnh (blob theo nội dung) ----------

    pub fn blob_path(&self, hash: &str) -> PathBuf {
        let safe: String = hash.chars().filter(|c| c.is_ascii_hexdigit()).collect();
        self.dir.join("blobs").join(safe)
    }

    pub fn has_blob(&self, hash: &str) -> bool {
        self.blob_path(hash).is_file()
    }

    pub fn put_blob(&self, bytes: &[u8]) -> Result<String> {
        let h = blake3::hash(bytes).to_hex().to_string();
        let p = self.blob_path(&h);
        if !p.exists() {
            let tmp = p.with_extension("tmp");
            std::fs::write(&tmp, bytes)?;
            std::fs::rename(tmp, &p)?;
        }
        Ok(h)
    }

    /// Lưu blob nhận từ máy khác: chỉ nhận nếu nội dung khớp hash.
    pub fn put_blob_checked(&self, hash: &str, bytes: &[u8]) -> Result<()> {
        if blake3::hash(bytes).to_hex().as_str() != hash {
            bail!("ảnh nhận được không khớp mã băm");
        }
        self.put_blob(bytes)?;
        Ok(())
    }

    pub fn get_blob(&self, hash: &str) -> Result<Vec<u8>> {
        Ok(std::fs::read(self.blob_path(hash))?)
    }

    pub fn delete_blob(&self, hash: &str) {
        let _ = std::fs::remove_file(self.blob_path(hash));
    }

    // ---------- Video gốc (chỉ trên máy chủ trận) ----------

    pub fn videos_dir(&self) -> PathBuf {
        self.dir.join("videos")
    }

    pub fn set_local_video(&self, match_id: &str, path: &Path) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO local_video (match_id, path) VALUES (?1, ?2)",
            params![match_id, path.to_string_lossy()],
        )?;
        Ok(())
    }

    pub fn local_video(&self, match_id: &str) -> Result<Option<PathBuf>> {
        let p: Option<String> = self
            .db
            .query_row("SELECT path FROM local_video WHERE match_id = ?1", [match_id], |r| r.get(0))
            .optional()?;
        Ok(p.map(PathBuf::from).filter(|p| p.is_file()))
    }

    /// Xoá file video gốc (nếu nằm trong thư mục của app) và bản ghi.
    pub fn remove_local_video(&self, match_id: &str) -> Result<()> {
        if let Some(p) = self.local_video(match_id)?
            && p.starts_with(self.videos_dir())
        {
            let _ = std::fs::remove_file(&p);
        }
        self.db.execute("DELETE FROM local_video WHERE match_id = ?1", [match_id])?;
        Ok(())
    }

    // ---------- Khoá/giá trị cục bộ (bản nháp bảng điểm, cài đặt) ----------

    pub fn kv_get(&self, k: &str) -> Result<Option<String>> {
        Ok(self.db.query_row("SELECT v FROM kv WHERE k = ?1", [k], |r| r.get(0)).optional()?)
    }

    pub fn kv_set(&self, k: &str, v: &str) -> Result<()> {
        self.db.execute("INSERT OR REPLACE INTO kv (k, v) VALUES (?1, ?2)", params![k, v])?;
        Ok(())
    }

    pub fn kv_del(&self, k: &str) -> Result<()> {
        self.db.execute("DELETE FROM kv WHERE k = ?1", [k])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        s.append(&id, Body::ProfileUpdated { name: "Minh 2".into(), avatar: "🔥".into() }).unwrap();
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
        let s = Store::open(&tmp("blob")).unwrap();
        let h = s.put_blob(b"hello").unwrap();
        assert!(s.has_blob(&h));
        assert_eq!(s.get_blob(&h).unwrap(), b"hello");
        assert!(s.put_blob_checked(&h, b"evil").is_err());
        assert!(!s.has_blob("../../etc"));
    }
}
