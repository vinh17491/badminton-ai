//! Lõi dữ liệu của app: danh tính, nhật ký sự kiện có chữ ký, trạng thái (bạn bè, trận, ELO,
//! quyền xem) tính từ sự kiện, và máy trạng thái chống chạy AI khi đang quay.
//! Thiết kế: docs/LOCAL_FIRST.md.

pub mod activity;
pub mod event;
pub mod group;
pub mod identity;
pub mod state;

pub use event::{Body, Event, MatchId, Mode};
pub use identity::{AccountId, Identity};
pub use state::{Match, Phase, State};
