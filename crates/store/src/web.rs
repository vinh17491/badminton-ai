//! Bản web: mọi thứ nằm trong bộ nhớ, ghi kèm xuống IndexedDB theo đúng thứ tự.

use anyhow::{Result, anyhow, bail};
use badminton_core::event::Event;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(module = "/src/idb.js")]
extern "C" {
    #[wasm_bindgen(catch)]
    async fn bm_open() -> Result<JsValue, JsValue>;
    fn bm_put(k: &str, v: JsValue);
    fn bm_del(k: &str);
    fn bm_error() -> Option<String>;
}

#[derive(Default)]
pub struct Store {
    dir: PathBuf,
    events: BTreeMap<String, Event>,
    /// Số thứ tự lớn nhất theo khoá ký.
    seqs: BTreeMap<String, u64>,
    ident: Option<(String, String)>,
    kv: BTreeMap<String, String>,
    blobs: BTreeMap<String, Vec<u8>>,
}

impl Store {
    pub async fn open_web() -> Result<Store> {
        let rows = bm_open().await.map_err(|e| anyhow!("trình duyệt không cho lưu dữ liệu: {e:?}"))?;
        let mut s = Store::default();
        for row in js_sys::Array::from(&rows).iter() {
            let row = js_sys::Array::from(&row);
            let Some(key) = row.get(0).as_string() else { continue };
            let v = row.get(1);
            let Some((kind, name)) = key.split_once('/') else { continue };
            match (kind, v.as_string()) {
                // Dòng hỏng thì bỏ qua (coi như chưa có, trạm hoặc máy khác gửi lại là lành).
                ("event", Some(j)) => {
                    if let Some(e) = serde_json::from_str::<Event>(&j).ok().filter(Event::intact) {
                        s.index(e);
                    }
                }
                ("kv", Some(t)) => {
                    s.kv.insert(name.into(), t);
                }
                ("identity", Some(j)) => s.ident = Some(serde_json::from_str(&j)?),
                ("blob", None) => {
                    s.blobs.insert(name.into(), js_sys::Uint8Array::new(&v).to_vec());
                }
                _ => {}
            }
        }
        Ok(s)
    }

    /// Lỗi ghi gần nhất (hết chỗ, chế độ riêng tư…) — giao diện phải báo cho người dùng.
    pub fn write_error() -> Option<String> {
        bm_error()
    }

    fn index(&mut self, e: Event) {
        let m = self.seqs.entry(e.data.signer.to_hex()).or_default();
        *m = (*m).max(e.data.seq);
        self.events.insert(e.id.clone(), e);
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub(crate) fn raw_identity(&self) -> Result<Option<(String, String)>> {
        Ok(self.ident.clone())
    }

    pub(crate) fn set_raw_identity(&mut self, phrase: &str, device_secret: &str) -> Result<()> {
        let v = (phrase.to_string(), device_secret.to_string());
        bm_put("identity/1", serde_json::to_string(&v)?.into());
        self.ident = Some(v);
        Ok(())
    }

    pub(crate) fn next_seq(&self, signer: &str) -> Result<u64> {
        Ok(self.seqs.get(signer).map_or(1, |s| s + 1))
    }

    pub(crate) fn put_event(&mut self, e: &Event) -> Result<bool> {
        if self.events.contains_key(&e.id) {
            return Ok(false);
        }
        bm_put(&format!("event/{}", e.id), serde_json::to_string(e)?.into());
        self.index(e.clone());
        Ok(true)
    }

    pub(crate) fn with_events<R>(&self, f: impl FnOnce(&BTreeMap<String, Event>) -> R) -> Result<R> {
        Ok(f(&self.events))
    }

    pub fn has_blob(&self, hash: &str) -> bool {
        self.blobs.contains_key(hash)
    }

    pub fn put_blob(&mut self, bytes: &[u8]) -> Result<String> {
        let h = blake3::hash(bytes).to_hex().to_string();
        if !self.has_blob(&h) {
            bm_put(&format!("blob/{h}"), js_sys::Uint8Array::from(bytes).into());
            self.blobs.insert(h.clone(), bytes.to_vec());
        }
        Ok(h)
    }

    pub fn get_blob(&self, hash: &str) -> Result<Vec<u8>> {
        self.blobs.get(hash).cloned().ok_or_else(|| anyhow!("không có ảnh"))
    }

    pub fn delete_blob(&mut self, hash: &str) {
        bm_del(&format!("blob/{hash}"));
        self.blobs.remove(hash);
    }

    pub fn videos_dir(&self) -> PathBuf {
        self.dir.join("videos")
    }

    pub fn set_local_video(&self, _match_id: &str, _path: &Path) -> Result<()> {
        bail!("bản web không lưu video")
    }

    pub fn local_video(&self, _match_id: &str) -> Result<Option<PathBuf>> {
        Ok(None)
    }

    pub fn remove_local_video(&self, _match_id: &str) -> Result<()> {
        Ok(())
    }

    pub fn kv_get(&self, k: &str) -> Result<Option<String>> {
        Ok(self.kv.get(k).cloned())
    }

    pub fn kv_set(&mut self, k: &str, v: &str) -> Result<()> {
        bm_put(&format!("kv/{k}"), v.into());
        self.kv.insert(k.into(), v.into());
        Ok(())
    }

    pub fn kv_del(&mut self, k: &str) -> Result<()> {
        bm_del(&format!("kv/{k}"));
        self.kv.remove(k);
        Ok(())
    }
}
