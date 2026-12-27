//! Tự đồng bộ qua Internet bằng các trạm chuyển tin Nostr công cộng, miễn phí, không đăng ký (D24).
//!
//! - Trạm chỉ thấy khối đã mã hoá: mọi máy trong nhóm giữ cùng một khoá (nằm trong gói tài khoản),
//!   từ đó suy ra khoá mã hoá và khoá ký. Trạm không đọc được tên, tỷ số hay ai chơi với ai.
//! - Trạm KHÔNG phải nơi lưu chính. Dữ liệu gốc ở máy mọi người; trạm mất gì thì máy nào còn sẽ gửi lại.
//! - Module này chỉ là máy trạng thái (vào khung chữ, ra khung chữ), không tự mở kết nối: app nối
//!   WebSocket bằng trình duyệt/webview nên chạy giống nhau trên web, Android, iPhone, máy tính.
//! - Không gửi ảnh và video.

use anyhow::{Result, anyhow};
use badminton_core::event::{Body, Event};
use badminton_core::identity::{Identity, random_bytes};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use k256::schnorr::SigningKey;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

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
/// Im lặng chừng này thì hỏi thử xem kết nối còn sống.
const IDLE_S: u64 = 240;
/// Gói mỗi phút lên một trạm. Trạm đếm theo địa chỉ mạng, mà cả nhóm ở sân chung một địa chỉ.
const RATE: usize = 6;
const GATHER_S: u64 = 5;
/// Trạm từ chối riêng một sự kiện chừng này lần thì thôi, tới lần nối sau.
const GIVE_UP: u32 = 4;
/// Ít khối hơn số này thì chắc chắn trạm đã trả hết trong một trang.
const FEW: usize = 50;
const HOLD_MAX_S: u64 = 1800;
const BAN_S: u64 = 600;
const BAN_MAX_S: u64 = 7200;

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
        let body = self.seal.decrypt(&Nonce::from(n), c).ok()?;
        serde_json::from_slice(&body).ok().or_else(|| {
            // Có sự kiện máy này chưa hiểu (bản app mới hơn): lấy phần còn lại.
            let each: Vec<Value> = serde_json::from_slice(&body).ok()?;
            Some(each.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect())
        })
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
    /// Trạm đang cấm: chưa nối lại trước giờ này.
    #[serde(default)]
    rest_until: u64,
    #[serde(default)]
    bans: u32,
}

/// Giờ hiện tại, tính bằng giây.
#[derive(Debug, Clone, Copy)]
pub struct Now {
    /// Đồng hồ máy: ghi vào gói tin. Có thể sai, có thể bị chỉnh lùi.
    pub wall: u64,
    /// Chỉ tăng, dùng để đếm giờ chờ.
    pub up: u64,
}

impl From<u64> for Now {
    fn from(t: u64) -> Now {
        Now { wall: t, up: t }
    }
}

fn short(id: &str) -> &str {
    id.get(..12).unwrap_or(id)
}

fn size(e: &Event) -> usize {
    serde_json::to_vec(e).map_or(usize::MAX / 2, |b| b.len() + 1)
}

/// Gửi được qua trạm không. Quá lớn (ví dụ bình luận dán cả trang chữ) thì chỉ đi đường nối thẳng.
pub fn fits(e: &Event) -> bool {
    size(e) <= BATCH + BATCH / 4
}

/// Kết quả trận: gửi ngay. Việc khác gom vài giây cho ít lệnh.
fn urgent(e: &Event) -> bool {
    matches!(e.body(), Body::MatchFinished { .. } | Body::ResultRevised { .. } | Body::MatchCancelled { .. })
}

/// Thêm ngẫu nhiên tới một nửa, để các máy chung mạng không thử lại cùng lúc.
fn jitter(s: u64) -> u64 {
    s + u32::from_le_bytes(random_bytes::<4>()) as u64 % (s / 2 + 1)
}

/// Đang gửi, chờ trạm trả lời.
struct Sending {
    id: String,
    at: u64,
    events: Vec<String>,
}

/// Một trạm. Giờ trong các trường `u64` là `Now::up`, trừ `newest` và phần đã lưu.
#[derive(Default)]
pub struct Relay {
    saved: Saved,
    /// Đang đọc toàn bộ: những gì trạm thật sự còn giữ.
    full: Option<BTreeSet<String>>,
    seen: HashSet<String>,
    page: (usize, u64, usize),
    /// Giờ gửi mới nhất thấy trên trạm: không thể vượt xa giờ thật, vì trạm từ chối gói từ tương lai.
    newest: u64,
    ready_at: Option<u64>,
    sending: Option<Sending>,
    /// Lần gửi trong phút vừa qua.
    spent: VecDeque<u64>,
    /// Sự kiện trạm chưa có → lúc máy này biết điều đó.
    born: HashMap<String, u64>,
    /// Lần cuối máy khác đưa thứ mới lên trạm này.
    quiet: u64,
    /// Sự kiện trạm từ chối → số lần.
    refused: HashMap<String, u32>,
    hold_until: u64,
    strikes: u32,
    ask_at: Option<u64>,
    heard: u64,
    probe: Option<u64>,
    /// Trạm chê giờ của máy này chạy nhanh: ghi lùi lại bấy nhiêu giây.
    behind: u64,
    redial: Option<u64>,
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

    /// Máy này làm mất thứ đã nhận (không ghi được vào kho): lần nối sau đọc lại toàn bộ.
    pub fn forget(&mut self) {
        self.saved.full_at = 0;
    }

    /// Còn phải nghỉ bao nhiêu giây mới được nối trạm này (trạm đang cấm).
    pub fn resting(&self, now: impl Into<Now>) -> u64 {
        // Đồng hồ bị chỉnh lùi thì cũng không nghỉ quá mức dài nhất.
        self.saved.rest_until.saturating_sub(now.into().wall).min(BAN_MAX_S * 3 / 2)
    }

    /// Nơi giữ kết nối hỏi đều đặn: `Some(n)` = đóng kết nối này, `n` giây sau nối lại.
    pub fn redial(&mut self) -> Option<u64> {
        self.redial.take()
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
    pub fn open(&mut self, k: &Keys, now: impl Into<Now>) -> Vec<String> {
        let now = now.into();
        self.close();
        self.redial = None;
        self.heard = now.up;
        self.refused.clear();
        vec![self.read(k, now)]
    }

    /// Bắt đầu đọc từ khối mới nhất, rồi giữ mở để nhận trực tiếp.
    fn read(&mut self, k: &Keys, now: Now) -> String {
        self.ready_at = None;
        self.ask_at = None;
        self.error = None;
        self.seen.clear();
        self.page = (0, u64::MAX, 0);
        self.full = (now.wall.saturating_sub(self.saved.full_at) > FULL_S).then(BTreeSet::new);
        self.ask(k, None)
    }

    pub fn close(&mut self) {
        self.ready_at = None;
        self.sending = None;
        self.ask_at = None;
        self.probe = None;
        self.born.clear();
    }

    /// Trạm không chịu nhận thêm: nghỉ gửi 1, 2, 4… tới 30 phút. Trạm khác không bị ảnh hưởng.
    fn back_off(&mut self, why: &str, now: Now) {
        self.error = Some(why.chars().take(120).collect());
        let base = if why.contains("banned") { BAN_S } else { 60 };
        self.hold_until = now.up + jitter((base << self.strikes.min(5)).min(HOLD_MAX_S));
        self.strikes += 1;
    }

    /// Trạm cấm máy này: đóng hẳn, 10, 20, 40… phút sau mới nối lại. Cứ nối liên tục thì càng bị cấm lâu.
    fn banned(&mut self, why: &str, now: Now) {
        let s = jitter((BAN_S << self.saved.bans.min(4)).min(BAN_MAX_S));
        self.saved.bans += 1;
        self.saved.rest_until = now.wall + s;
        self.close();
        self.error = Some(why.chars().take(120).collect());
        self.redial = Some(s);
    }

    /// Nhận một khung từ trạm. Trả về (sự kiện nhận được, khung cần gửi lại).
    pub fn receive(&mut self, k: &Keys, frame: &str, now: impl Into<Now>) -> (Vec<Event>, Vec<String>) {
        let now = now.into();
        let Ok(v) = serde_json::from_str::<Value>(frame) else { return Default::default() };
        self.heard = now.up;
        self.probe = None;
        let text = |i: usize| v[i].as_str().unwrap_or_default();
        match text(0) {
            "EVENT" => {
                let (id, at) = (v[2]["id"].as_str().unwrap_or_default(), v[2]["created_at"].as_u64().unwrap_or(0));
                if !self.seen.insert(id.into()) {
                    return Default::default();
                }
                self.page.1 = self.page.1.min(at);
                self.page.2 += 1;
                self.newest = self.newest.max(at);
                let Some(mut evs) = v[2]["content"].as_str().and_then(|c| k.unpack(c)) else { return Default::default() };
                // Bản hỏng không tính là trạm đã có: máy nào còn bản lành sẽ gửi bù.
                evs.retain(Event::verify);
                if self.ready() {
                    self.saved.since = self.saved.since.max(at.min(now.wall));
                }
                let mut news = false;
                for e in &evs {
                    self.born.remove(short(&e.id));
                    news |= self.saved.known.insert(short(&e.id).into());
                    if let Some(f) = &mut self.full {
                        f.insert(short(&e.id).into());
                    }
                }
                if news && self.sending.as_ref().is_none_or(|s| s.id != id) {
                    self.quiet = now.up;
                }
                (evs, vec![])
            }
            // Khung đầu giữ mở để nhận trực tiếp; các trang cũ hơn đọc lùi dần tới khi hết.
            "EOSE" if self.ready_at.is_none() && self.ask_at.is_none() && text(1) == format!("p{}", self.page.0) => {
                let mut out = Vec::new();
                if self.page.0 > 0 {
                    out.push(json!(["CLOSE", text(1)]).to_string());
                }
                let (n, oldest, got) = self.page;
                // Đọc nhanh mà được ít khối thì chắc chắn chưa chạm giới hạn mỗi trang của trạm.
                if got > 0 && (self.full.is_some() || n > 0 || got >= FEW) {
                    self.page = (n + 1, oldest, 0);
                    out.push(self.ask(k, Some(oldest)));
                } else {
                    if let Some(f) = self.full.take() {
                        self.saved.known = f;
                        self.saved.full_at = now.wall;
                    }
                    // Chỉ dời mốc khi đã đọc hết: rớt mạng giữa chừng thì lần sau đọc lại từ mốc cũ.
                    self.saved.since = self.saved.since.max(self.newest.min(now.wall));
                    self.saved.bans = 0;
                    self.ready_at = Some(now.up);
                }
                (vec![], out)
            }
            "OK" => {
                if let Some(s) = self.sending.take_if(|s| s.id == text(1)) {
                    let why = text(3);
                    // "replaced": trạm đang giữ bản mới hơn của đúng gói này.
                    if v[2].as_bool() == Some(true) || why.starts_with("duplicate") || why.starts_with("replaced") {
                        for id in s.events {
                            self.born.remove(&id);
                            self.refused.remove(&id);
                            self.saved.known.insert(id);
                        }
                        self.error = None;
                        self.strikes = 0;
                    } else if ["created_at", "creation date", "timestamp", "future"].iter().any(|w| why.contains(w)) && self.behind < 30 * 86_400 {
                        self.error = Some("đồng hồ máy này sai giờ".into());
                        self.behind = (self.behind * 24).max(3600);
                    } else {
                        if !limit(why) {
                            for id in s.events {
                                *self.refused.entry(id).or_default() += 1;
                            }
                        }
                        self.back_off(why, now);
                    }
                }
                Default::default()
            }
            // Mất đăng ký nhận trực tiếp hoặc trang đang đọc: lát nữa xin lại.
            "CLOSED" if text(1) == "p0" || self.ready_at.is_none() && text(1) == format!("p{}", self.page.0) => {
                if text(2).contains("banned") {
                    self.banned(text(2), now);
                } else {
                    self.back_off(text(2), now);
                    self.ready_at = None;
                    self.ask_at = Some(self.hold_until);
                }
                Default::default()
            }
            "NOTICE" => {
                if text(1).contains("banned") {
                    self.banned(text(1), now);
                } else if limit(text(1)) {
                    self.back_off(text(1), now);
                }
                Default::default()
            }
            "EOSE" if text(1) == "hb" => (vec![], vec![json!(["CLOSE", "hb"]).to_string()]),
            _ => Default::default(),
        }
    }

    /// Gọi mỗi giây; trả khung cần gửi. Mỗi lần một gói gồm những sự kiện trạm chưa có.
    /// - Kết quả trận của mình: gửi ngay, kèm mọi thứ của mình đang chờ. Việc khác của mình: gom `GATHER_S`.
    /// - Của người khác: chờ `wait` giây (mỗi máy một số) kể từ lúc biết, và từ lúc trạm hết nhận đồ mới,
    ///   để cả nhóm không cùng gửi một thứ.
    pub fn push(&mut self, k: &Keys, offer: &[Event], me: &Identity, now: impl Into<Now>, wait: u64) -> Option<String> {
        let now = now.into();
        if self.ask_at.is_some_and(|t| now.up >= t) {
            return Some(self.read(k, now));
        }
        // Kết nối chết mà không báo (đổi WiFi, máy ngủ): hỏi một câu, không ai trả lời thì nối lại.
        if self.sending.as_ref().map(|s| s.at).or(self.probe).is_some_and(|t| now.up >= t + ACK_S && self.heard <= t) {
            self.redial = Some(0);
            self.close();
            return None;
        }
        let ready = self.ready_at?;
        if self.sending.take_if(|s| now.up >= s.at + ACK_S).is_some() {
            self.back_off("trạm không trả lời", now);
        }
        if self.sending.is_none() && self.probe.is_none() && now.up >= self.heard + IDLE_S {
            self.probe = Some(now.up);
            return Some(json!(["REQ", "hb", {"kinds": [KIND], "authors": [k.author], "limit": 1}]).to_string());
        }
        while self.spent.front().is_some_and(|t| now.up >= t + 60) {
            self.spent.pop_front();
        }
        if now.up < self.hold_until || self.sending.is_some() || self.spent.len() >= RATE {
            return None;
        }
        let mut missing: Vec<&Event> = offer.iter().filter(|e| !self.has(&e.id)).collect();
        for e in &missing {
            if !self.born.contains_key(short(&e.id)) {
                self.born.insert(short(&e.id).into(), now.up);
                if !fits(e) {
                    self.refused.insert(short(&e.id).into(), GIVE_UP);
                }
            }
        }
        missing.retain(|e| self.refused.get(short(&e.id)).is_none_or(|n| *n < GIVE_UP));
        let age = |e: &Event| now.up.saturating_sub(self.born[short(&e.id)]);
        // "Của mình" là do chính máy này ký: điện thoại và laptop chung tài khoản cũng không gửi trùng nhau.
        let (root, device) = (me.account(), me.device_id());
        let mine = |e: &Event| e.author() == root && (e.data.signer == root || e.data.signer == device);
        let (mut own, mut other): (Vec<&Event>, Vec<&Event>) = missing.into_iter().partition(|e| mine(e));
        let clean = |e: &Event| !self.refused.contains_key(short(&e.id));
        // Chừa phần cho kết quả trận: việc không gấp chỉ dùng nửa số lượt mỗi phút.
        let calm = self.spent.len() < RATE / 2;
        if !own.iter().any(|e| clean(e) && urgent(e) || calm && age(e) >= GATHER_S) {
            own.clear();
        }
        if !calm || now.up < ready.max(self.quiet) + wait {
            other.clear();
        }
        other.retain(|e| age(e) >= wait);
        own.sort_by_key(|e| std::cmp::Reverse((e.data.time_ms, &e.id)));
        other.sort_by_key(|e| (e.data.time_ms, &e.id));
        let all: Vec<&Event> = own.into_iter().chain(other).collect();
        let mut batch: Vec<&Event> = Vec::new();
        let mut total = 0;
        for e in all.iter().filter(|e| clean(e)) {
            let n = size(e);
            if !batch.is_empty() && total + n > BATCH {
                break;
            }
            total += n;
            batch.push(e);
        }
        if batch.is_empty() {
            // Thứ từng bị từ chối thì gửi riêng từng cái, để một cái hỏng không kéo cả gói.
            batch.extend(all.into_iter().min_by_key(|e| self.refused.get(short(&e.id))));
        }
        if batch.is_empty() {
            return None;
        }
        // Máy chậm giờ: ghi theo giờ mới nhất thấy trên trạm, kẻo máy khác (chỉ hỏi vài ngày gần đây) bỏ sót.
        let at = match self.behind {
            0 => now.wall.max(self.newest),
            _ if self.newest > 0 => self.newest + 1,
            b => now.wall.saturating_sub(b),
        };
        let (id, frame) = k.pack(&batch, at).ok()?;
        self.sending = Some(Sending { id, at: now.up, events: batch.iter().map(|e| short(&e.id).into()).collect() });
        self.spent.push_back(now.up);
        Some(frame)
    }
}

fn limit(why: &str) -> bool {
    ["rate-limit", "rate limit", "too many", "too much", "too fast", "slow down", "banned"].iter().any(|w| why.contains(w))
}

#[cfg(test)]
#[path = "long.rs"]
mod long;

#[cfg(test)]
mod tests {
    use super::*;
    use badminton_core::event::{Body, make};
    use badminton_core::identity::Keypair;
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
        fn flush(&mut self, r: &mut Relay, k: &Keys, offer: &[Event], me: &Identity, now: &mut u64) -> usize {
            let mut n = 0;
            let mut calm = 0;
            while calm < 100 {
                *now += 1;
                calm += 1;
                if let Some(f) = r.push(k, offer, me, *now, 30) {
                    n += f.starts_with("[\"EVENT") as usize;
                    self.run(r, k, vec![f], *now);
                    calm = 0;
                }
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
        assert!(hub.flush(&mut r, &k, &evs, &a, &mut now) > 4);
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
        assert_eq!(hub.flush(&mut b, &k, &evs, &a, &mut now), 0);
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
        hub.flush(&mut r, &k, &evs, &a, &mut now);
        hub.log.clear();
        now += FULL_S + 100;
        let mut r = Relay::new(Some(&r.save()));
        let q = r.open(&k, now);
        hub.run(&mut r, &k, q, now);
        assert!(r.push(&k, &evs, &b, now, 30).is_none(), "của người khác thì chờ");
        now += 31;
        assert_eq!(hub.flush(&mut r, &k, &evs, &b, &mut now), 1);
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
        assert!(r.push(&k, &evs, &a, 100, 0).is_none(), "việc không gấp thì gom vài giây");
        let mut now = 105;
        let mut rests = Vec::new();
        for _ in 0..3 {
            let sent: Value = serde_json::from_str(&r.push(&k, &evs, &a, now, 0).unwrap()).unwrap();
            assert!(r.push(&k, &evs, &a, now + 1, 0).is_none(), "chờ trạm trả lời");
            r.receive(&k, &json!(["OK", sent[1]["id"], false, "rate-limited: chậm lại"]).to_string(), now + 2);
            assert!(r.error.is_some());
            let t = (now + 3..).find(|&t| {
                r.receive(&k, "[]", t); // trạm vẫn sống
                r.push(&k, &[], &a, t, 0);
                t >= r.hold_until
            });
            rests.push(t.unwrap() - now);
            now = t.unwrap();
        }
        assert!(rests[0] >= 60 && rests[1] >= 120 && rests[2] >= 240, "nghỉ lâu dần: {rests:?}");
    }

    /// Nối xong, trạm trống.
    fn ready(k: &Keys, saved: Option<&str>, now: u64) -> Relay {
        let mut r = Relay::new(saved);
        r.open(k, now);
        r.receive(k, r#"["EOSE","p0"]"#, now);
        assert!(r.ready());
        r
    }
    fn event_id(frame: &str) -> String {
        serde_json::from_str::<Value>(frame).unwrap()[1]["id"].as_str().unwrap().into()
    }
    fn deliver(k: &Keys, evs: &[Event], at: u64) -> String {
        let f: Value = serde_json::from_str(&k.pack(&evs.iter().collect::<Vec<_>>(), at).unwrap().1).unwrap();
        json!(["EVENT", "p0", f[1]]).to_string()
    }

    /// Máy B nhận trận của A từ trạm 1; trạm 2 chưa kịp chuyển. B không được gửi lại ngay lên trạm 2.
    #[test]
    fn does_not_echo_what_another_device_just_sent() {
        let (k, a, b) = (Keys::new(SECRET).unwrap(), me(), me());
        let evs = notes(&a, 1);
        let mut r = ready(&k, None, 4900);
        for t in 5000..5030 {
            assert!(r.push(&k, &evs, &b, t, 30).is_none(), "gửi hộ sau {} giây", t - 5000);
        }
        assert!(r.push(&k, &evs, &b, 5031, 30).is_some(), "chủ không gửi được thì gửi hộ");
        // Laptop cùng tài khoản với điện thoại vừa gửi cũng vậy.
        let laptop = Identity { root: a.root.clone(), device: Keypair::generate() };
        let mut r = ready(&k, None, 4900);
        assert!((5000..5030).all(|t| r.push(&k, &evs, &laptop, t, 30).is_none()));
    }

    /// Rớt mạng giữa lúc đọc lùi: lần sau phải đọc tiếp phần còn thiếu.
    #[test]
    fn broken_read_does_not_skip_older_pages() {
        let (k, a) = (Keys::new(SECRET).unwrap(), me());
        let saved = json!({"since": 1_000_000, "full_at": 1_000_000, "known": []}).to_string();
        let now = 1_000_000 + 250_000; // vắng gần 3 ngày
        let mut r = Relay::new(Some(&saved));
        let first: Value = serde_json::from_str(&r.open(&k, now)[0]).unwrap();
        r.receive(&k, &deliver(&k, &notes(&a, 1), now - 5), now);
        r.close();
        let mut r = Relay::new(Some(&r.save()));
        let again: Value = serde_json::from_str(&r.open(&k, now + 10)[0]).unwrap();
        assert_eq!(first[2]["since"], again[2]["since"]);
    }

    /// Trạm đã có bản mới hơn của đúng gói này: coi như đã gửi, không gửi lại mãi.
    #[test]
    fn replaced_means_the_relay_already_has_it() {
        let (k, a) = (Keys::new(SECRET).unwrap(), me());
        let evs = notes(&a, 1);
        let mut r = ready(&k, None, 1000);
        let id = event_id(&r.push(&k, &evs, &a, 1100, 0).or_else(|| r.push(&k, &evs, &a, 1110, 0)).unwrap());
        r.receive(&k, &json!(["OK", id, false, "replaced: have newer event"]).to_string(), 1111);
        assert!(r.has(&evs[0].id) && r.error.is_none());
    }

    /// Trạm cắt đăng ký nhận trực tiếp: phải xin lại, không được tưởng là vẫn đang nhận.
    #[test]
    fn closed_subscription_is_asked_again() {
        let (k, a) = (Keys::new(SECRET).unwrap(), me());
        let mut r = ready(&k, None, 1000);
        r.receive(&k, r#"["CLOSED","p0","error: shutting down idle subscription"]"#, 2000);
        assert!(!r.ready());
        assert!((2001..2200).any(|t| r.push(&k, &[], &a, t, 30).is_some_and(|f| f.contains("REQ"))));
    }

    /// Một gói trạm không nhận (quá lớn, bị lọc) không được chặn các trận sau nó.
    #[test]
    fn refused_event_does_not_block_the_rest() {
        let (k, a) = (Keys::new(SECRET).unwrap(), me());
        let big = |n: usize| make(&a, 1, Body::CommentAdded { match_id: "m".into(), text: "x".repeat(n) });
        let mut evs = vec![big(200_000), big(42_000)];
        evs.extend(notes(&a, 3));
        let mut r = ready(&k, None, 1000);
        for t in 1001..2500 {
            if let Some(f) = r.push(&k, &evs, &a, t, 0) {
                if f.starts_with("[\"REQ") {
                    r.receive(&k, r#"["EOSE","hb"]"#, t);
                    continue;
                }
                assert!(f.len() < 64_000);
                let ok = f.len() < 50_000;
                r.receive(&k, &json!(["OK", event_id(&f), ok, if ok { "" } else { "invalid: event too large" }]).to_string(), t);
            }
        }
        assert!(evs[2..].iter().all(|e| r.has(&e.id)));
    }

    /// 9 máy chung một trạm, một máy lưu trận, 8 máy kia biết trước qua trạm khác: đúng một lệnh gửi.
    #[test]
    fn nine_devices_send_a_match_once() {
        let k = Keys::new(SECRET).unwrap();
        let ids: Vec<Identity> = (0..9).map(|_| me()).collect();
        let game = vec![make(&ids[0], 1, Body::MatchFinished { match_id: "m".into(), result: badminton_core::event::MatchResult { games: vec![(21, 9)], winner: scoring::Team::A, rallies: None } })];
        let mut all: Vec<Relay> = (0..9).map(|_| ready(&k, None, 1000)).collect();
        for owner_online in [true, false] {
            let mut sent = 0;
            let mut first = 0;
            for r in &mut all {
                *r = ready(&k, None, 1000);
            }
            for t in 1100..1200 {
                for i in (!owner_online as usize)..9 {
                    let Some(f) = all[i].push(&k, &game, &ids[i], t, 15 + 5 * i as u64) else { continue };
                    if sent == 0 {
                        first = t - 1100;
                    }
                    sent += 1;
                    let v: Value = serde_json::from_str(&f).unwrap();
                    let (echo, ok) = (json!(["EVENT", "p0", v[1]]).to_string(), json!(["OK", v[1]["id"], true, ""]).to_string());
                    all.iter_mut().for_each(|r| {
                        r.receive(&k, &echo, t);
                    });
                    all[i].receive(&k, &ok, t);
                }
            }
            assert_eq!(sent, 1);
            assert!(if owner_online { first == 0 } else { first >= 15 }, "{first}");
        }
    }

    /// Trạm cấm: đóng hẳn, nghỉ ít nhất 10 phút rồi lâu dần, tắt mở app vẫn nhớ. Bản app cũ vẫn đọc được phần đã lưu.
    #[test]
    fn banned_relay_is_left_alone() {
        let (k, a) = (Keys::new(SECRET).unwrap(), me());
        let mut r = ready(&k, None, 10_000);
        let note = r#"["NOTICE","banned: too many rate-limit violations"]"#;
        r.receive(&k, note, 10_001);
        let s = r.redial().unwrap();
        assert!((600..=900).contains(&s) && !r.ready() && r.redial().is_none());
        assert!(r.push(&k, &notes(&a, 1), &a, 10_100, 0).is_none());
        let mut r = Relay::new(Some(&r.save()));
        assert_eq!(r.resting(10_001), s);
        assert_eq!(r.resting(20_000), 0);
        r.open(&k, 20_000);
        r.receive(&k, note, 20_001);
        assert!(r.redial().unwrap() >= 1200);
        #[derive(Deserialize)]
        #[allow(dead_code)]
        struct Old {
            since: u64,
            full_at: u64,
            known: BTreeSet<String>,
        }
        serde_json::from_str::<Old>(&r.save()).unwrap();
        assert!(ready(&k, Some(r#"{"since":5,"full_at":19000,"known":["abc"]}"#), 20_000).has("abc"));
    }

    /// Đường truyền chết mà không báo: phát hiện khi gửi, và khi im lặng quá lâu.
    #[test]
    fn dead_link_is_noticed() {
        let (k, a) = (Keys::new(SECRET).unwrap(), me());
        let evs = notes(&a, 1);
        let mut r = ready(&k, None, 1000);
        assert!((1001..1040).any(|t| { r.push(&k, &evs, &a, t, 0); r.redial() == Some(0) }));
        let mut r = ready(&k, None, 1000);
        let ask = (1001..2000).find(|&t| r.push(&k, &[], &a, t, 0).is_some()).unwrap();
        r.receive(&k, r#"["EOSE","hb"]"#, ask + 1);
        assert!((ask + 2..ask + 100).all(|t| r.push(&k, &[], &a, t, 0).is_none() && r.redial().is_none()));
        let ask = (ask + 100..9000).find(|&t| r.push(&k, &[], &a, t, 0).is_some()).unwrap();
        assert!((ask + 1..ask + 30).any(|t| { r.push(&k, &[], &a, t, 0); r.redial() == Some(0) }));
    }

    /// Đồng hồ máy được chỉnh lùi 2 giờ khi app đang mở: vẫn gửi tiếp ngay.
    #[test]
    fn clock_moved_back_does_not_stall() {
        let (k, a) = (Keys::new(SECRET).unwrap(), me());
        let mut r = ready(&k, None, 100_000);
        let evs = notes(&a, 1);
        let sent = (0..10).filter(|&t| r.push(&k, &evs, &a, Now { wall: 92_800 + t, up: 100_001 + t }, 0).is_some()).count();
        assert_eq!(sent, 1);
    }

    /// Bản app sau này có loại sự kiện mới: máy cũ vẫn đọc được phần nó hiểu trong cùng gói.
    #[test]
    fn unknown_event_does_not_drop_the_whole_batch() {
        let (k, a) = (Keys::new(SECRET).unwrap(), me());
        let e = notes(&a, 1).remove(0);
        let mut future = serde_json::to_value(&e).unwrap();
        future["body"]["type"] = json!("SomethingNew");
        let body = k.seal.encrypt(&Nonce::from([1; 12]), serde_json::to_vec(&json!([future, e])).unwrap().as_slice()).unwrap();
        let content = B64.encode([&[1u8; 12][..], &body].concat());
        let mut r = ready(&k, None, 1000);
        let (got, _) = r.receive(&k, &json!(["EVENT", "p0", {"id": "x", "created_at": 1000, "content": content}]).to_string(), 1000);
        assert_eq!(got, vec![e]);
    }

    /// Nội dung hỏng trên một trạm không được tính là trạm đó đã có sự kiện.
    #[test]
    fn damaged_copy_does_not_count_as_stored() {
        let (k, a) = (Keys::new(SECRET).unwrap(), me());
        let e = notes(&a, 1).remove(0);
        let mut bad = e.clone();
        bad.data.time_ms += 1;
        let mut r = ready(&k, None, 1000);
        r.receive(&k, &deliver(&k, &[bad], 1000), 1000);
        assert!(!r.has(&e.id));
    }

    /// Điện thoại chạy nhanh 2 ngày: trạm từ chối "giờ tương lai"; vẫn phải gửi được kết quả.
    #[test]
    fn fast_clock_still_gets_through() {
        let (k, a, b) = (Keys::new(SECRET).unwrap(), me(), me());
        let real = 1_800_000_000u64;
        let evs = notes(&a, 1);
        let mut r = Relay::new(None);
        r.open(&k, real + 172_800);
        r.receive(&k, &deliver(&k, &notes(&b, 1), real - 600), real + 172_800);
        for p in ["p0", "p1"] {
            r.receive(&k, &json!(["EOSE", p]).to_string(), real + 172_800);
        }
        for t in 0..60 {
            if let Some(f) = r.push(&k, &evs, &a, real + 172_800 + t, 0) {
                let v: Value = serde_json::from_str(&f).unwrap();
                let ok = v[1]["created_at"].as_u64().unwrap() <= real + 900;
                r.receive(&k, &json!(["OK", event_id(&f), ok, if ok { "" } else { "invalid: created_at too late" }]).to_string(), real + 172_800 + t);
            }
        }
        assert!(r.has(&evs[0].id));
    }

    /// Điện thoại chậm 5 ngày: gói phải mang giờ đủ mới để máy đang mở nhận trực tiếp được.
    #[test]
    fn slow_clock_is_still_seen_by_others() {
        let (k, a, b) = (Keys::new(SECRET).unwrap(), me(), me());
        let real = 1_800_000_000u64;
        let slow = real - 5 * 86_400;
        let mut r = Relay::new(None);
        r.open(&k, slow);
        r.receive(&k, &deliver(&k, &notes(&b, 1), real - 600), slow);
        for p in ["p0", "p1"] {
            r.receive(&k, &json!(["EOSE", p]).to_string(), slow);
        }
        let evs = notes(&a, 1);
        let f = (0..20).find_map(|t| r.push(&k, &evs, &a, slow + t, 0)).unwrap();
        let v: Value = serde_json::from_str(&f).unwrap();
        assert!(v[1]["created_at"].as_u64().unwrap() >= real - 600 - MARGIN_S);
    }
}
