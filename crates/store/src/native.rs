//! SQLite cho sự kiện + danh tính, thư mục `blobs/` cho ảnh, `videos/` cho video gốc.

use anyhow::{Context, Result};
use badminton_core::event::Event;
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

    /// (12 từ, khoá bí mật thiết bị dạng hex)
    pub(crate) fn raw_identity(&self) -> Result<Option<(String, String)>> {
        Ok(self
            .db
            .query_row("SELECT phrase, device_secret FROM identity WHERE k = 1", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?)
    }

    pub(crate) fn set_raw_identity(&self, phrase: &str, device_secret: &str) -> Result<()> {
        self.db.execute(
            "INSERT INTO identity (k, phrase, device_secret) VALUES (1, ?1, ?2)",
            params![phrase, device_secret],
        )?;
        Ok(())
    }

    // ---------- Sự kiện ----------

    pub(crate) fn next_seq(&self, signer: &str) -> Result<u64> {
        let s: Option<i64> =
            self.db.query_row("SELECT MAX(seq) FROM events WHERE signer = ?1", [signer], |r| r.get(0))?;
        Ok(s.map_or(1, |x| x as u64 + 1))
    }

    pub(crate) fn put_event(&mut self, e: &Event) -> Result<bool> {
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
