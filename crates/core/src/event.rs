//! Nhật ký sự kiện có chữ ký. Dữ liệu chỉ được THÊM, không ghi đè (LOCAL_FIRST 2.1).

use crate::identity::{AccountId, DeviceId, Identity, Keypair, PubKey, Sig};
use scoring::{Format, Kind, Team};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

/// ID sự kiện = BLAKE3 của nội dung đã ký (hex).
pub type EventId = String;
/// ID trận (hex 16 byte ngẫu nhiên).
pub type MatchId = String;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    /// Quay tự động: quay → dừng → nhập tỷ số. Không tự phân tích.
    AutoRecord,
    /// Tự bấm điểm (trọng tài), không có video.
    Referee,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhotoRef {
    /// BLAKE3 của file ảnh (hex) — địa chỉ nội dung.
    pub hash: String,
    /// Giây trong video.
    pub t: f64,
    pub caption: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaRef {
    Video,
    Photo(String),
}

/// Thẻ cá nhân do chính người chơi trang trí (D21). Chỉ để hiển thị, không ảnh hưởng ELO.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Card {
    /// Khoá ảnh nền đóng kèm app (vd "lindan"); rỗng = mặc định.
    pub banner: String,
    pub motto: String,
    /// Tay thuận, lối đánh: chữ tự chọn trong app.
    pub hand: String,
    pub style: String,
    /// Sáu chỉ số TỰ CHẤM 1–99, theo thứ tự `SELF_AXES` trong app.
    pub skills: Option<[u8; 6]>,
}

/// Kết quả trận: tỷ số từng ván + bên thắng.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchResult {
    pub games: Vec<(u8, u8)>,
    pub winner: Team,
    /// Danh sách bên thắng từng rally (chế độ trọng tài) — để xem lại diễn biến.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rallies: Option<Vec<Team>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Body {
    // --- Tài khoản ---
    AccountCreated {
        name: String,
        avatar: String,
    },
    ProfileUpdated {
        name: String,
        avatar: String,
        /// Không có (bản cũ) = giữ thẻ hiện tại. Phải bỏ qua khi rỗng để chữ ký sự kiện cũ vẫn khớp.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        card: Option<Card>,
    },
    /// Ký bằng KHOÁ GỐC: cho phép một thiết bị đại diện tài khoản.
    DeviceAdded {
        device: DeviceId,
        label: String,
    },
    DeviceRevoked {
        device: DeviceId,
    },

    // --- Bạn bè ---
    FriendRequested {
        to: AccountId,
    },
    FriendAccepted {
        from: AccountId,
    },
    FriendDeclined {
        from: AccountId,
    },
    Unfriended {
        other: AccountId,
    },

    // --- Trận (phòng chờ) ---
    MatchCreated {
        match_id: MatchId,
        kind: Kind,
        ranked: bool,
        mode: Mode,
        format: Format,
        /// Người được mời (phải là bạn của chủ trận).
        invited: Vec<AccountId>,
        /// Chủ trận có cùng chơi không (không → chỉ làm trọng tài).
        owner_plays: bool,
    },
    InviteAccepted {
        match_id: MatchId,
    },
    InviteDeclined {
        match_id: MatchId,
    },
    TeamsSet {
        match_id: MatchId,
        team_a: Vec<AccountId>,
        team_b: Vec<AccountId>,
        first_server: Team,
        server_player: u8,
        receiver_player: u8,
    },
    MatchStarted {
        match_id: MatchId,
    },
    MatchFinished {
        match_id: MatchId,
        result: MatchResult,
    },
    MatchCancelled {
        match_id: MatchId,
    },

    // --- Kết quả & ELO (LOCAL_FIRST 10.4) ---
    /// Chỉ còn trong dữ liệu cũ (trước D23), không ảnh hưởng gì. Giữ để đọc được nhật ký cũ.
    /// Kèm ELO hiện tại của người xác nhận (đầu chuỗi sổ ELO của họ).
    ResultConfirmed {
        match_id: MatchId,
        result_rev: u32,
        /// Trận cuối trong chuỗi ELO (cùng loại đơn/đôi) mà người này dựa vào; None = chưa có trận nào.
        based_on: Option<MatchId>,
        rating: i32,
        games: u32,
        ruleset: u32,
    },
    ResultDisputed {
        match_id: MatchId,
        result_rev: u32,
        reason: String,
    },
    /// Chủ trận sửa kết quả (trong 24 giờ sau khi lưu); ELO tự tính lại.
    /// `rev` = số phiên bản kết quả mới (phiên bản đầu là 0, lần sửa đầu là 1).
    ResultRevised {
        match_id: MatchId,
        rev: u32,
        result: MatchResult,
    },

    // --- Nội dung của chủ trận ---
    VideoAttached {
        match_id: MatchId,
        hash: String,
        duration_s: f64,
        source: String,
    },
    AnalysisCompleted {
        match_id: MatchId,
        summary: serde_json::Value,
    },
    PhotosPublished {
        match_id: MatchId,
        photos: Vec<PhotoRef>,
    },
    MediaDeleted {
        match_id: MatchId,
        media: MediaRef,
    },
    MatchNoteEdited {
        match_id: MatchId,
        note: String,
    },

    // --- Xã hội ---
    ReactionSet {
        match_id: MatchId,
        emoji: Option<String>,
    },
    CommentAdded {
        match_id: MatchId,
        text: String,
    },
}

impl Body {
    /// Hai lệnh thuộc loại "lần sau đè lần trước" của cùng một thứ (hồ sơ, quan hệ bạn bè, ghi chú,
    /// cảm xúc, ảnh…). Không tính lệnh về kết quả trận: giờ của chúng quyết định ELO và hạn 24 giờ.
    fn overrides(&self, by: &AccountId, old: &Body, old_by: &AccountId) -> bool {
        use Body::*;
        let friend = |b: &Body| match b {
            FriendRequested { to: x } | FriendAccepted { from: x } | FriendDeclined { from: x } | Unfriended { other: x } => Some(*x),
            _ => None,
        };
        if let Some(x) = friend(self) {
            return friend(old).is_some_and(|y| (*by, x) == (*old_by, y) || (*by, x) == (y, *old_by));
        }
        by == old_by
            && match (self, old) {
                (ProfileUpdated { .. }, ProfileUpdated { .. } | AccountCreated { .. }) => true,
                (ReactionSet { match_id: a, .. }, ReactionSet { match_id: b, .. }) => a == b,
                (MatchNoteEdited { match_id: a, .. }, MatchNoteEdited { match_id: b, .. }) => a == b,
                (AnalysisCompleted { match_id: a, .. }, AnalysisCompleted { match_id: b, .. }) => a == b,
                (
                    VideoAttached { match_id: a, .. } | PhotosPublished { match_id: a, .. } | MediaDeleted { match_id: a, .. },
                    VideoAttached { match_id: b, .. } | PhotosPublished { match_id: b, .. } | MediaDeleted { match_id: b, .. },
                ) => a == b,
                _ => false,
            }
    }

    pub fn match_id(&self) -> Option<&MatchId> {
        use Body::*;
        match self {
            MatchCreated { match_id, .. }
            | InviteAccepted { match_id }
            | InviteDeclined { match_id }
            | TeamsSet { match_id, .. }
            | MatchStarted { match_id }
            | MatchFinished { match_id, .. }
            | MatchCancelled { match_id }
            | ResultConfirmed { match_id, .. }
            | ResultDisputed { match_id, .. }
            | ResultRevised { match_id, .. }
            | VideoAttached { match_id, .. }
            | AnalysisCompleted { match_id, .. }
            | PhotosPublished { match_id, .. }
            | MediaDeleted { match_id, .. }
            | MatchNoteEdited { match_id, .. }
            | ReactionSet { match_id, .. }
            | CommentAdded { match_id, .. } => Some(match_id),
            _ => None,
        }
    }
}

/// Phần được ký.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Unsigned {
    pub author: AccountId,
    /// Khoá đã ký: khoá gốc (== author) hoặc một khoá thiết bị.
    pub signer: PubKey,
    /// Số thứ tự tăng dần theo từng khoá ký.
    pub seq: u64,
    /// Giờ máy (ms) — chỉ để hiển thị và phân xử "sửa sau cùng"; KHÔNG dùng cho ELO.
    pub time_ms: u64,
    pub body: Body,
}

impl Unsigned {
    fn digest(&self) -> blake3::Hash {
        let bytes = serde_json::to_vec(self).expect("sự kiện luôn tuần tự hoá được");
        blake3::hash(&bytes)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub id: EventId,
    #[serde(flatten)]
    pub data: Unsigned,
    pub sig: Sig,
}

impl Event {
    pub fn sign(data: Unsigned, key: &Keypair) -> Self {
        debug_assert_eq!(data.signer, key.public());
        let d = data.digest();
        Event {
            id: d.to_hex().to_string(),
            sig: key.sign(d.as_bytes()),
            data,
        }
    }

    /// Nội dung còn khớp ID (chưa bị hỏng khi lưu). Rẻ hơn `verify` nhiều; đủ cho sự kiện mà chính máy
    /// này đã kiểm chữ ký lúc cất vào kho.
    pub fn intact(&self) -> bool {
        self.data.digest().to_hex().as_str() == self.id
    }

    /// Kiểm tra ID và chữ ký (chưa kiểm tra khoá ký có được phép đại diện tài khoản không —
    /// việc đó cần trạng thái, xem `state`).
    pub fn verify(&self) -> bool {
        // Kiểm chữ ký là phần chậm nhất khi dựng trạng thái nên chỉ làm một lần cho mỗi (nội dung, chữ ký).
        // Mã băm luôn tính lại từ nội dung, nên sửa nội dung thì không trúng bộ nhớ này.
        static OK: OnceLock<Mutex<HashSet<([u8; 32], [u8; 64])>>> = OnceLock::new();
        let d = self.data.digest();
        if d.to_hex().as_str() != self.id {
            return false;
        }
        let key = (*d.as_bytes(), self.sig.0);
        let seen = || OK.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
        if seen().contains(&key) {
            return true;
        }
        let ok = self.data.signer.verify(d.as_bytes(), &self.sig.0);
        if ok {
            seen().insert(key);
        }
        ok
    }

    pub fn author(&self) -> AccountId {
        self.data.author
    }
    pub fn body(&self) -> &Body {
        &self.data.body
    }
}

#[cfg(target_arch = "wasm32")]
pub fn now_ms() -> u64 {
    js_sys::Date::now() as u64
}

#[cfg(not(target_arch = "wasm32"))]
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Tạo sự kiện cho một danh tính. `seq` do nơi lưu trữ cấp (tăng dần).
pub fn make(id: &Identity, seq: u64, body: Body) -> Event {
    make_at(id, seq, now_ms(), body)
}

pub fn make_at(id: &Identity, seq: u64, time_ms: u64, body: Body) -> Event {
    let root_only = matches!(
        body,
        Body::DeviceAdded { .. } | Body::DeviceRevoked { .. } | Body::AccountCreated { .. }
    );
    let key = if root_only { &id.root } else { &id.device };
    Event::sign(
        Unsigned {
            author: id.account(),
            signer: key.public(),
            seq,
            time_ms,
            body,
        },
        key,
    )
}

/// Giờ ghi cho một lệnh mới: giờ máy, nhưng luôn sau lệnh cũ mà nó đè lên. Đồng hồ từng chạy nhanh rồi
/// được chỉnh lại thì lần sửa sau vẫn thắng.
pub fn stamp<'a>(by: &AccountId, body: &Body, known: impl IntoIterator<Item = &'a Event>) -> u64 {
    let last = known.into_iter().filter(|e| body.overrides(by, e.body(), &e.author())).map(|e| e.data.time_ms).max();
    now_ms().max(last.map_or(0, |t| t.saturating_add(1)))
}

pub fn new_match_id() -> MatchId {
    hex::encode(crate::identity::random_bytes::<16>())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::Keypair;

    #[test]
    fn signed_event_roundtrip_and_tamper() {
        let id = Identity {
            root: Keypair::generate(),
            device: Keypair::generate(),
        };
        let e = make(
            &id,
            1,
            Body::ProfileUpdated {
                name: "Minh".into(),
                avatar: "🏸".into(),
                card: None,
            },
        );
        assert!(e.verify());
        assert_eq!(e.data.signer, id.device_id());
        let json = serde_json::to_string(&e).unwrap();
        let back: Event = serde_json::from_str(&json).unwrap();
        assert!(back.verify());
        assert_eq!(back, e);
        let tampered = json.replace("Minh", "Hack");
        let t: Event = serde_json::from_str(&tampered).unwrap();
        assert!(!t.verify());
        let created = make(
            &id,
            2,
            Body::AccountCreated {
                name: "M".into(),
                avatar: "".into(),
            },
        );
        assert_eq!(created.data.signer, id.account());
    }
}
