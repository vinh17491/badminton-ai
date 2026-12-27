//! Tự đồng bộ qua Internet bằng các trạm chuyển tin Nostr công cộng, miễn phí, không đăng ký (D24).
//!
//! - Trạm chỉ thấy khối đã mã hoá: mọi máy trong nhóm giữ cùng một khoá (nằm trong gói tài khoản),
//!   từ đó suy ra khoá mã hoá và khoá ký. Trạm không đọc được tên, tỷ số hay ai chơi với ai.
//! - Trạm KHÔNG phải nơi lưu chính. Dữ liệu gốc ở máy mọi người; trạm mất gì thì máy nào còn sẽ gửi lại.
//! - Module này chỉ là máy trạng thái (vào khung chữ, ra khung chữ), không tự mở kết nối: app nối
//!   WebSocket bằng trình duyệt/webview nên chạy giống nhau trên web, Android, iPhone, máy tính.
//! - Không gửi ảnh và video.

use anyhow::{Result, anyhow};
use badminton_core::event::Event;
use badminton_core::identity::{AccountId, random_bytes};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use k256::schnorr::SigningKey;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap, HashSet};

/// Nhiều trạm cùng lúc: một trạm hỏng hoặc xoá dữ liệu thì vẫn còn trạm khác.
pub const RELAYS: [&str; 4] = ["wss://relay.damus.io", "wss://relay.primal.net", "wss://nostr.mom", "wss://relay.nostr.net"];

/// "Dữ liệu riêng của ứng dụng" (NIP-78): các trạm lưu lại, app Nostr khác không hiển thị.
const KIND: u32 = 30078;
const PAGE: usize = 200;
/// Cỡ một gói trước khi mã hoá; nhiều trạm từ chối gói quá 64 KB.
const BATCH: usize = 36_000;
/// Mỗi 3 ngày đọc lại toàn bộ để phát hiện trạm đã xoá gì; đọc nhanh thì lùi 2 ngày phòng đồng hồ lệch.
const FULL_S: u64 = 3 * 86_400;
const MARGIN_S: u64 = 2 * 86_400;
const ACK_S: u64 = 20;

pub struct Keys {
    seal: ChaCha20Poly1305,
    sign: SigningKey,
    author: String,
}

impl Keys {
    /// Suy từ khoá nhóm 32 byte (hex).
    pub fn new(secret: &str) -> Result<Keys> {
        let s: [u8; 32] = hex::decode(secret)?.try_into().map_err(|_| anyhow!("khoá kênh sai độ dài"))?;
        let seal = blake3::derive_key("badminton-ai relay encryption v1", &s);
        let sign = SigningKey::from_bytes(&blake3::derive_key("badminton-ai relay signing v1", &s)).map_err(|e| anyhow!("{e}"))?;
        let author = hex::encode(sign.verifying_key().to_bytes());
        Ok(Keys { seal: ChaCha20Poly1305::new(&Key::from(seal)), sign, author })
    }

    fn pack(&self, evs: &[&Event], now: u64) -> Result<(String, String)> {
        let nonce = random_bytes::<12>();
        let body = self.seal.encrypt(&Nonce::from(nonce), serde_json::to_vec(evs)?.as_slice()).map_err(|_| anyhow!("không mã hoá được"))?;
        let content = B64.encode([&nonce[..], &body].concat());
        // Cùng nội dung thì cùng thẻ: hai máy gửi trùng, trạm chỉ giữ một bản.
        let mut h = blake3::Hasher::new_derive_key("badminton-ai relay batch v1");
        evs.iter().for_each(|e| {
            h.update(e.id.as_bytes());
        });
        let tags = json!([["d", h.finalize().to_hex()[..32]]]);
        let id = Sha256::digest(serde_json::to_vec(&json!([0, self.author, now, KIND, tags, content]))?);
        let sig = self.sign.sign_prehash_with_aux_rand(&id.into(), &random_bytes::<32>()).map_err(|e| anyhow!("{e}"))?;
        let id = hex::encode(id);
        let frame = json!(["EVENT", {"id": id, "pubkey": self.author, "created_at": now, "kind": KIND, "tags": tags, "content": content, "sig": hex::encode(sig.to_bytes())}]);
        Ok((id, frame.to_string()))
    }

    /// Mã hoá có xác thực nên không cần tin trạm: khối giả hoặc bị sửa không mở được.
    fn unpack(&self, content: &str) -> Option<Vec<Event>> {
        let b = B64.decode(content).ok()?;
        let (n, c) = b.split_at_checked(12)?;
        let n: [u8; 12] = n.try_into().ok()?;
        serde_json::from_slice(&self.seal.decrypt(&Nonce::from(n), c).ok()?).ok()
    }
}

/// Phần nhớ giữa các lần mở app.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Saved {
    /// Giờ (giây) của khối mới nhất đã thấy, và lần đọc toàn bộ gần nhất.
    since: u64,
    full_at: u64,
    /// 12 ký tự đầu của id các sự kiện trạm đang giữ.
    known: BTreeSet<String>,
}

fn short(id: &str) -> &str {
    id.get(..12).unwrap_or(id)
}

/// Một trạm.
#[derive(Default)]
pub struct Relay {
    saved: Saved,
    /// Đang đọc toàn bộ: những gì trạm thật sự còn giữ.
    full: Option<BTreeSet<String>>,
    seen: HashSet<String>,
    page: (usize, u64, usize),
    ready_at: Option<u64>,
    sending: HashMap<String, (u64, Vec<String>)>,
    hold_until: u64,
    pub error: Option<String>,
}

impl Relay {
    pub fn new(saved: Option<&str>) -> Relay {
        Relay { saved: saved.and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default(), ..Default::default() }
    }

    pub fn save(&self) -> String {
        serde_json::to_string(&self.saved).unwrap_or_default()
    }

    /// Đã đọc xong dữ liệu có sẵn, đang nhận trực tiếp.
    pub fn ready(&self) -> bool {
        self.ready_at.is_some()
    }

    pub fn has(&self, id: &str) -> bool {
        self.saved.known.contains(short(id))
    }

    fn ask(&self, k: &Keys, until: Option<u64>) -> String {
        let mut f = json!({"kinds": [KIND], "authors": [k.author], "limit": PAGE});
        if self.full.is_none() {
            f["since"] = json!(self.saved.since.saturating_sub(MARGIN_S));
        }
        if let Some(u) = until {
            f["until"] = json!(u);
        }
        json!(["REQ", format!("p{}", self.page.0), f]).to_string()
    }

    /// Vừa nối được trạm.
    pub fn open(&mut self, k: &Keys, now: u64) -> Vec<String> {
        self.ready_at = None;
        self.error = None;
        self.sending.clear();
        self.seen.clear();
        self.page = (0, u64::MAX, 0);
        self.full = (now.saturating_sub(self.saved.full_at) > FULL_S).then(BTreeSet::new);
        vec![self.ask(k, None)]
    }

    pub fn close(&mut self) {
        self.ready_at = None;
        self.sending.clear();
    }

    /// Nhận một khung từ trạm. Trả về (sự kiện nhận được, khung cần gửi lại).
    pub fn receive(&mut self, k: &Keys, frame: &str, now: u64) -> (Vec<Event>, Vec<String>) {
        let Ok(v) = serde_json::from_str::<Value>(frame) else { return Default::default() };
        let text = |i: usize| v[i].as_str().unwrap_or_default();
        match text(0) {
            "EVENT" => {
                let (id, at) = (v[2]["id"].as_str().unwrap_or_default(), v[2]["created_at"].as_u64().unwrap_or(0));
                if !self.seen.insert(id.into()) {
                    return Default::default();
                }
                self.page.1 = self.page.1.min(at);
                self.page.2 += 1;
                let Some(evs) = v[2]["content"].as_str().and_then(|c| k.unpack(c)) else { return Default::default() };
                self.saved.since = self.saved.since.max(at.min(now));
                for e in &evs {
                    self.saved.known.insert(short(&e.id).into());
                    if let Some(f) = &mut self.full {
                        f.insert(short(&e.id).into());
                    }
                }
                (evs, vec![])
            }
            // Khung đầu giữ mở để nhận trực tiếp; các trang cũ hơn đọc lùi dần tới khi hết.
            "EOSE" if self.ready_at.is_none() && text(1) == format!("p{}", self.page.0) => {
                let mut out = Vec::new();
                if self.page.0 > 0 {
                    out.push(json!(["CLOSE", text(1)]).to_string());
                }
                let (n, oldest, got) = self.page;
                if got > 0 {
                    self.page = (n + 1, oldest, 0);
                    out.push(self.ask(k, Some(oldest)));
                } else {
                    if let Some(f) = self.full.take() {
                        self.saved.known = f;
                        self.saved.full_at = now;
                    }
                    self.ready_at = Some(now);
                }
                (vec![], out)
            }
            "OK" => {
                if let Some((_, ids)) = self.sending.remove(text(1)) {
                    if v[2].as_bool() == Some(true) || text(3).starts_with("duplicate") {
                        self.saved.known.extend(ids);
                        self.error = None;
                    } else {
                        self.error = Some(text(3).chars().take(120).collect());
                        self.hold_until = now + 60;
                    }
                }
                Default::default()
            }
            "CLOSED" => {
                self.error = Some(text(2).chars().take(120).collect());
                Default::default()
            }
            _ => Default::default(),
        }
    }

    /// Gọi đều đặn: gửi một gói gồm những sự kiện trạm chưa có. Sự kiện của mình gửi ngay; của người
    /// khác thì chờ `wait` giây (mỗi máy một số) để cả nhóm không cùng gửi lại một thứ.
    pub fn push(&mut self, k: &Keys, offer: &[Event], me: &AccountId, now: u64, wait: u64) -> Option<String> {
        let ready = self.ready_at?;
        self.sending.retain(|_, (t, _)| now < *t + ACK_S);
        if now < self.hold_until || !self.sending.is_empty() {
            return None;
        }
        let mut size = 0;
        let mut batch: Vec<&Event> = Vec::new();
        for e in offer.iter().filter(|e| !self.has(&e.id) && (e.author() == *me || now >= ready + wait)) {
            let n = serde_json::to_vec(e).map_or(0, |b| b.len() + 1);
            if !batch.is_empty() && size + n > BATCH {
                break;
            }
            size += n;
            batch.push(e);
        }
        if batch.is_empty() {
            return None;
        }
        let (id, frame) = k.pack(&batch, now).ok()?;
        self.sending.insert(id, (now, batch.iter().map(|e| short(&e.id).into()).collect()));
        Some(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use badminton_core::event::{Body, make};
    use badminton_core::identity::{Identity, Keypair};
    use k256::schnorr::{Signature, VerifyingKey};

    const SECRET: &str = "0707070707070707070707070707070707070707070707070707070707070707";

    fn me() -> Identity {
        Identity { root: Keypair::generate(), device: Keypair::generate() }
    }
    fn notes(id: &Identity, n: u64) -> Vec<Event> {
        (0..n).map(|i| make(id, i, Body::MatchNoteEdited { match_id: "m".into(), note: format!("Ghi chú bí mật {i} {}", "x".repeat(300)) })).collect()
    }

    /// Trạm giả: lưu khối, trả theo trang như trạm thật (mới nhất trước, tối đa `cap` khối).
    struct Fake {
        log: Vec<Value>,
        cap: usize,
    }
    impl Fake {
        fn handle(&mut self, frame: &str) -> Vec<String> {
            let v: Value = serde_json::from_str(frame).unwrap();
            match v[0].as_str().unwrap() {
                "EVENT" => {
                    let e = &v[1];
                    // Kiểm đúng như trạm thật: id = sha256 của mảng chuẩn, chữ ký BIP340.
                    let id = Sha256::digest(serde_json::to_vec(&json!([0, e["pubkey"], e["created_at"], e["kind"], e["tags"], e["content"]])).unwrap());
                    assert_eq!(hex::encode(id), e["id"].as_str().unwrap());
                    let vk = VerifyingKey::from_bytes(&hex::decode(e["pubkey"].as_str().unwrap()).unwrap()).unwrap();
                    let sig = Signature::try_from(hex::decode(e["sig"].as_str().unwrap()).unwrap().as_slice()).unwrap();
                    vk.verify_raw(&id, &sig).unwrap();
                    self.log.retain(|x| x["tags"] != e["tags"]);
                    self.log.push(e.clone());
                    vec![json!(["OK", e["id"], true, ""]).to_string()]
                }
                "REQ" => {
                    let f = &v[2];
                    let mut hit: Vec<&Value> = self.log.iter().filter(|e| {
                        let t = e["created_at"].as_u64().unwrap();
                        t >= f["since"].as_u64().unwrap_or(0) && t <= f["until"].as_u64().unwrap_or(u64::MAX)
                    }).collect();
                    hit.sort_by_key(|e| std::cmp::Reverse(e["created_at"].as_u64()));
                    let mut out: Vec<String> = hit.iter().take(self.cap).map(|e| json!(["EVENT", v[1], e]).to_string()).collect();
                    out.push(json!(["EOSE", v[1]]).to_string());
                    out
                }
                _ => vec![],
            }
        }
        /// Chạy tới khi im; trả sự kiện nhận được.
        fn run(&mut self, r: &mut Relay, k: &Keys, mut send: Vec<String>, now: u64) -> Vec<Event> {
            let mut got = Vec::new();
            while let Some(f) = send.pop() {
                for reply in self.handle(&f) {
                    let (e, more) = r.receive(k, &reply, now);
                    got.extend(e);
                    send.extend(more);
                }
            }
            got
        }
        fn flush(&mut self, r: &mut Relay, k: &Keys, offer: &[Event], me: &AccountId, now: &mut u64) -> usize {
            let mut n = 0;
            while let Some(f) = r.push(k, offer, me, *now, 30) {
                self.run(r, k, vec![f], *now);
                *now += 1;
                n += 1;
            }
            n
        }
    }

    #[test]
    fn publish_encrypted_then_other_device_reads_all_pages() {
        let (k, a) = (Keys::new(SECRET).unwrap(), me());
        let mut hub = Fake { log: vec![], cap: 2 };
        let evs = notes(&a, 400);
        let mut now = 1_800_000_000;
        let mut r = Relay::new(None);
        let q = r.open(&k, now);
        assert!(hub.run(&mut r, &k, q, now).is_empty() && r.ready());
        assert!(hub.flush(&mut r, &k, &evs, &a.account(), &mut now) > 4);
        assert!(evs.iter().all(|e| r.has(&e.id)));
        let raw = serde_json::to_string(&hub.log).unwrap();
        assert!(!raw.contains("bí mật") && !raw.contains(&a.account().to_hex()), "trạm không được đọc nội dung");
        assert!(hub.log.iter().all(|e| e.to_string().len() < 64_000), "gói phải dưới 64 KB");

        let mut b = Relay::new(None);
        let q = b.open(&k, now);
        let mut got: Vec<String> = hub.run(&mut b, &k, q, now).into_iter().map(|e| e.id).collect();
        got.sort();
        let mut want: Vec<String> = evs.iter().map(|e| e.id.clone()).collect();
        want.sort();
        assert_eq!(got, want);
        // Không có gì mới thì không gửi lại, kể cả sau khi tắt mở app.
        let mut b = Relay::new(Some(&b.save()));
        let q = b.open(&k, now);
        hub.run(&mut b, &k, q, now);
        assert_eq!(hub.flush(&mut b, &k, &evs, &a.account(), &mut now), 0);
    }

    #[test]
    fn relay_that_lost_data_is_refilled_by_any_device_after_a_wait() {
        let (k, a, b) = (Keys::new(SECRET).unwrap(), me(), me());
        let mut hub = Fake { log: vec![], cap: 100 };
        let evs = notes(&a, 5);
        let mut now = 1_800_000_000;
        let mut r = Relay::new(None);
        let q = r.open(&k, now);
        hub.run(&mut r, &k, q, now);
        hub.flush(&mut r, &k, &evs, &a.account(), &mut now);
        hub.log.clear();
        now += FULL_S + 100;
        let mut r = Relay::new(Some(&r.save()));
        let q = r.open(&k, now);
        hub.run(&mut r, &k, q, now);
        assert!(r.push(&k, &evs, &b.account(), now, 30).is_none(), "của người khác thì chờ");
        now += 31;
        assert_eq!(hub.flush(&mut r, &k, &evs, &b.account(), &mut now), 1);
        assert_eq!(hub.log.len(), 1);
    }

    #[test]
    fn rejects_garbage_and_backs_off_when_refused() {
        let (k, a) = (Keys::new(SECRET).unwrap(), me());
        let other = Keys::new(&"09".repeat(32)).unwrap();
        let evs = notes(&a, 1);
        let mut r = Relay::new(None);
        r.open(&k, 100);
        let (_, f) = other.pack(&evs.iter().collect::<Vec<_>>(), 100).unwrap();
        let fake: Value = serde_json::from_str(&f).unwrap();
        for bad in ["", "{}", "[]", "[\"EVENT\"]", &json!(["EVENT", "p0", fake[1]]).to_string()] {
            assert!(r.receive(&k, bad, 100).0.is_empty());
        }
        r.receive(&k, r#"["EOSE","p0"]"#, 100);
        r.receive(&k, r#"["EOSE","p1"]"#, 100);
        assert!(r.ready());
        let sent: Value = serde_json::from_str(&r.push(&k, &evs, &a.account(), 100, 0).unwrap()).unwrap();
        assert!(r.push(&k, &evs, &a.account(), 101, 0).is_none(), "chờ trạm trả lời");
        r.receive(&k, &json!(["OK", sent[1]["id"], false, "rate-limited: chậm lại"]).to_string(), 102);
        assert!(r.push(&k, &evs, &a.account(), 110, 0).is_none() && r.error.is_some());
        assert!(r.push(&k, &evs, &a.account(), 170, 0).is_some());
    }
}
