//! Đồng bộ không server của riêng mình (LOCAL_FIRST 2.4, 10.5).
//!
//! - **Qua Internet:** `relay`, tự động cho nhóm tạo sẵn (D24). Phần dưới là đường nối thẳng hai máy.
//! - **Tìm nhau:** gói UDP broadcast trong mạng nội bộ (cổng 47474), chỉ là gợi ý.
//! - **Kết nối:** TCP + mã hoá Noise (NN, ChaCha20-Poly1305). Mỗi bên ký mã băm bắt tay bằng
//!   khoá thiết bị và gửi bằng chứng thiết bị (sự kiện DeviceAdded ký bởi khoá gốc) →
//!   biết chắc đang nói chuyện với tài khoản nào, chống giả mạo/nghe lén.
//! - **Bản web:** trình duyệt không có TCP/UDP nên chạy cùng giao thức này trên WebRTC (`Link`).
//! - **Trao đổi:** mỗi bên chỉ gửi sự kiện mà bên kia ĐƯỢC PHÉP xem; rồi ảnh của các trận đó.
//!   Video gốc không bao giờ được gửi.

#[cfg(not(target_arch = "wasm32"))]
pub mod discovery;
pub mod relay;
#[cfg(not(target_arch = "wasm32"))]
mod tcp;
#[cfg(not(target_arch = "wasm32"))]
pub use tcp::{serve, serve_shared, sync_shared, sync_with};

use anyhow::{Result, anyhow, bail};
use badminton_core::event::{Body, Event};
use badminton_core::identity::{AccountId, Identity, Sig};
use badminton_core::state::State;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use store::Store;

const NOISE: &str = "Noise_NN_25519_ChaChaPoly_BLAKE2s";
const MAX_FRAME: usize = 65535;
const CHUNK: usize = 60000;
const MAX_MSG: usize = 64 * 1024 * 1024;
pub const PROTOCOL: u32 = 1;

/// Sự kiện được gửi cho `peer` hay không, theo trạng thái của máy gửi.
pub fn visible_to(s: &State, e: &Event, peer: &AccountId) -> bool {
    let author = e.author();
    if author == *peer {
        return true;
    }
    use Body::*;
    match e.body() {
        AccountCreated { .. } | ProfileUpdated { .. } | DeviceAdded { .. } | DeviceRevoked { .. } => {
            s.are_friends(peer, &author)
                || s.friend_status(peer, &author) != badminton_core::state::FriendStatus::None
                || s.matches.values().any(|m| {
                    (m.owner == author || m.invited.contains(&author)) && s.can_view(peer, &m.id)
                })
        }
        FriendRequested { to } => to == peer,
        FriendAccepted { from } | FriendDeclined { from } => from == peer,
        Unfriended { other } => other == peer,
        b => b.match_id().is_some_and(|mid| s.can_view(peer, mid)),
    }
}

/// Những gì đưa lên kênh chung của nhóm: mọi thứ ít nhất một thành viên khác được xem. Việc riêng với
/// người ngoài nhóm (ví dụ lời kết bạn) không đưa lên.
pub fn offer(store: &Store, me: &AccountId, members: &[AccountId]) -> Result<Vec<Event>> {
    let st = store.state()?;
    Ok(store.events()?.into_iter().filter(|e| members.iter().any(|m| m != me && visible_to(&st, e, m))).collect())
}

/// Lưu những sự kiện nhận từ máy khác. Bỏ sự kiện sai chữ ký, và trận do người lạ tự ghi tên mình vào
/// (một máy là lưu được trận nên phải chặn ở đây). Trả số sự kiện mới.
pub fn accept(store: &mut Store, me: &AccountId, evs: Vec<Event>) -> Result<usize> {
    Ok(take(store, me, evs, None)?.0)
}

/// Như `accept`, trả thêm những trận chưa nhận vì chủ trận chưa phải bạn: lời kết bạn có thể tới sau
/// (trạm trả mới nhất trước), nơi gọi giữ lại rồi thử lần nữa.
/// `from`: máy đang nối thẳng. Máy của người không phải bạn thì chỉ được đưa sự kiện do bạn mình ký, để
/// người lạ cùng WiFi không bịa được trận giữa hai người bạn của mình.
/// Lỗi nghĩa là kho không ghi được (đầy, hỏng), không phải sự kiện sai.
pub fn take(store: &mut Store, me: &AccountId, evs: Vec<Event>, from: Option<&AccountId>) -> Result<(usize, Vec<Event>)> {
    let mut new = 0;
    let mut held = Vec::new();
    let invites_me = |e: &Event| matches!(e.body(), Body::MatchCreated { invited, .. } if invited.contains(me) && e.author() != *me);
    let doubt = |e: &Event| invites_me(e) || from.is_some() && e.body().match_id().is_some();
    // Bạn bè trước, để trận đi cùng lúc với lời kết bạn vẫn được nhận.
    let (later, first): (Vec<Event>, Vec<Event>) = evs.into_iter().partition(doubt);
    for e in first.iter().filter(|e| e.verify()) {
        new += store.insert(e)? as usize;
    }
    let mut st = None;
    for e in later {
        if store.has_event(&e.id)? || !e.verify() {
            continue;
        }
        if st.is_none() {
            st = Some(store.friends()?);
        }
        let s = st.as_ref().expect("vừa đặt");
        let known = |p: &AccountId| p == me || s.are_friends(me, p);
        if from.is_some_and(|p| !known(p)) && !known(&e.author()) {
            continue;
        }
        if invites_me(&e) && !s.may_enlist(&e.author(), me, e.data.time_ms) {
            held.push(e);
            continue;
        }
        new += store.insert(&e)? as usize;
    }
    Ok((new, held))
}

/// Mã băm ảnh mà `peer` được phép nhận.
pub fn visible_blobs(s: &State, peer: &AccountId) -> BTreeSet<String> {
    s.matches
        .values()
        .filter(|m| s.can_view(peer, &m.id))
        .flat_map(|m| m.photos.iter().map(|p| p.hash.clone()))
        .collect()
}

#[derive(Debug, Serialize, Deserialize)]
struct Hello {
    protocol: u32,
    account: AccountId,
    /// Chữ ký của khoá thiết bị lên mã băm bắt tay.
    sig: Sig,
    /// Sự kiện DeviceAdded (ký bởi khoá gốc) chứng minh thiết bị thuộc tài khoản.
    device_proof: Event,
    /// Sự kiện hồ sơ của mình (tên, ảnh) để bên kia hiện tên ngay.
    profile: Vec<Event>,
}

#[derive(Debug, Serialize, Deserialize)]
enum Msg {
    Hello(Box<Hello>),
    Inventory(Vec<String>),
    Want(Vec<String>),
    Events(Vec<Event>),
    BlobWant(Vec<String>),
    Blob { hash: String, data: Vec<u8> },
    Done,
    /// Giữ phiên mở: bên khởi tạo hỏi, bên kia trả lời "có gì mới không".
    Ping,
    Pong { changed: bool },
}

/// Đường truyền từng khung (≤ 65535 byte), đúng thứ tự.
#[allow(async_fn_in_trait)]
pub trait Link {
    async fn send(&mut self, frame: &[u8]) -> Result<()>;
    async fn recv(&mut self) -> Result<Vec<u8>>;
}

/// Mượn kho dữ liệu trong chốc lát. KHÔNG giữ qua `await` (trên web giao diện chạy cùng luồng).
pub trait StoreAccess {
    fn with<R>(&self, f: impl FnOnce(&mut Store) -> R) -> R;
}

struct Channel<L: Link> {
    link: L,
    noise: snow::TransportState,
}

impl<L: Link> Channel<L> {
    async fn send_raw(&mut self, bytes: &[u8]) -> Result<()> {
        let mut out = vec![0u8; MAX_FRAME];
        let header = (bytes.len() as u32).to_be_bytes();
        let n = self.noise.write_message(&header, &mut out)?;
        self.link.send(&out[..n]).await?;
        for chunk in bytes.chunks(CHUNK) {
            let n = self.noise.write_message(chunk, &mut out)?;
            self.link.send(&out[..n]).await?;
        }
        Ok(())
    }

    async fn recv_raw(&mut self) -> Result<Vec<u8>> {
        let mut plain = vec![0u8; MAX_FRAME];
        let f = self.link.recv().await?;
        let n = self.noise.read_message(&f, &mut plain)?;
        if n != 4 {
            bail!("khung đầu sai");
        }
        let total = u32::from_be_bytes(plain[..4].try_into()?) as usize;
        if total > MAX_MSG {
            bail!("tin nhắn quá lớn");
        }
        let mut msg = Vec::with_capacity(total);
        while msg.len() < total {
            let f = self.link.recv().await?;
            let n = self.noise.read_message(&f, &mut plain)?;
            msg.extend_from_slice(&plain[..n]);
        }
        if msg.len() != total {
            bail!("độ dài tin nhắn sai");
        }
        Ok(msg)
    }

    async fn send(&mut self, m: &Msg) -> Result<()> {
        self.send_raw(&serde_json::to_vec(m)?).await
    }

    async fn recv(&mut self) -> Result<Msg> {
        Ok(serde_json::from_slice(&self.recv_raw().await?)?)
    }
}

/// Bắt tay Noise; trả về kênh mã hoá + mã băm bắt tay (để ký xác thực).
async fn handshake<L: Link>(mut link: L, initiator: bool) -> Result<(Channel<L>, Vec<u8>)> {
    let b = snow::Builder::new(NOISE.parse()?);
    let mut hs = if initiator { b.build_initiator()? } else { b.build_responder()? };
    let mut buf = vec![0u8; MAX_FRAME];
    let mut tmp = vec![0u8; MAX_FRAME];
    if initiator {
        let n = hs.write_message(&[], &mut buf)?;
        link.send(&buf[..n]).await?;
        let f = link.recv().await?;
        hs.read_message(&f, &mut tmp)?;
    } else {
        let f = link.recv().await?;
        hs.read_message(&f, &mut tmp)?;
        let n = hs.write_message(&[], &mut buf)?;
        link.send(&buf[..n]).await?;
    }
    let hash = hs.get_handshake_hash().to_vec();
    Ok((Channel { link, noise: hs.into_transport_mode()? }, hash))
}

fn device_proof(events: &[Event], me: &Identity) -> Result<Event> {
    events
        .iter()
        .find(|e| {
            e.data.signer == me.account()
                && matches!(e.body(), Body::DeviceAdded { device, .. } if *device == me.device_id())
        })
        .cloned()
        .ok_or_else(|| anyhow!("thiếu sự kiện DeviceAdded của máy này"))
}

fn check_hello(h: &Hello, hs_hash: &[u8]) -> Result<AccountId> {
    if h.protocol != PROTOCOL {
        bail!("phiên bản giao thức khác nhau ({} ≠ {PROTOCOL}) — hãy cập nhật app", h.protocol);
    }
    let p = &h.device_proof;
    let Body::DeviceAdded { device, .. } = p.body() else { bail!("bằng chứng thiết bị sai loại") };
    if !p.verify() || p.data.signer != h.account || p.author() != h.account {
        bail!("bằng chứng thiết bị không hợp lệ");
    }
    if !device.verify(hs_hash, &h.sig.0) {
        bail!("chữ ký bắt tay sai");
    }
    Ok(h.account)
}

/// Kết quả một phiên đồng bộ.
#[derive(Debug, Default, Clone)]
pub struct Report {
    pub peer: Option<AccountId>,
    pub received_events: usize,
    pub sent_events: usize,
    pub received_blobs: usize,
    pub sent_blobs: usize,
}

/// `first`: tin nhắn mở đầu đã nhận sẵn (bên trả lời trong phiên giữ mở).
async fn exchange<L: Link, S: StoreAccess>(ch: &mut Channel<L>, store: &S, me: &Identity, hs_hash: &[u8], initiator: bool, first: Option<Msg>) -> Result<Report> {
    let mine = store.with(|s| s.events())?;
    let hello = Hello {
        protocol: PROTOCOL,
        account: me.account(),
        sig: me.device.sign(hs_hash),
        device_proof: device_proof(&mine, me)?,
        profile: mine
            .iter()
            .filter(|e| e.author() == me.account() && matches!(e.body(), Body::AccountCreated { .. } | Body::ProfileUpdated { .. }))
            .cloned()
            .collect(),
    };
    let peer_hello = if initiator {
        ch.send(&Msg::Hello(Box::new(hello))).await?;
        ch.recv().await?
    } else {
        let h = match first {
            Some(m) => m,
            None => ch.recv().await?,
        };
        ch.send(&Msg::Hello(Box::new(hello))).await?;
        h
    };
    let Msg::Hello(ph) = peer_hello else { bail!("bên kia không chào hỏi đúng") };
    let peer = check_hello(&ph, hs_hash)?;
    let mut rep = Report { peer: Some(peer), ..Default::default() };
    // Lưu bằng chứng thiết bị + hồ sơ của bên kia (đã kiểm chữ ký trong insert).
    for e in std::iter::once(&ph.device_proof).chain(ph.profile.iter()) {
        if e.author() == peer && store.with(|s| s.insert(e))? {
            rep.received_events += 1;
        }
    }

    // Hai lượt: người khởi tạo gửi trước, rồi đổi vai.
    for turn in 0..2 {
        let sending = (turn == 0) == initiator;
        if sending {
            let (all, st) = store.with(|s| anyhow::Ok((s.events()?, s.state()?)))?;
            let offer: Vec<&Event> = all.iter().filter(|e| visible_to(&st, e, &peer)).collect();
            ch.send(&Msg::Inventory(offer.iter().map(|e| e.id.clone()).collect())).await?;
            let Msg::Want(want) = ch.recv().await? else { bail!("mong đợi Want") };
            let want: HashSet<String> = want.into_iter().collect();
            let send: Vec<Event> = offer.into_iter().filter(|e| want.contains(&e.id)).cloned().collect();
            rep.sent_events += send.len();
            ch.send(&Msg::Events(send)).await?;
        } else {
            let Msg::Inventory(inv) = ch.recv().await? else { bail!("mong đợi Inventory") };
            let mut want = Vec::new();
            for id in inv {
                if !store.with(|s| s.has_event(&id))? {
                    want.push(id);
                }
            }
            ch.send(&Msg::Want(want)).await?;
            let Msg::Events(evs) = ch.recv().await? else { bail!("mong đợi Events") };
            rep.received_events += store.with(|s| take(s, &me.account(), evs, Some(&peer)))?.0;
        }
    }

    // Ảnh: mỗi bên xin những ảnh mình thiếu trong các trận mình xem được.
    for turn in 0..2 {
        let asking = (turn == 0) == initiator;
        if asking {
            let st = store.with(|s| s.state())?;
            let need: Vec<String> =
                visible_blobs(&st, &me.account()).into_iter().filter(|h| !store.with(|s| s.has_blob(h))).collect();
            ch.send(&Msg::BlobWant(need)).await?;
            loop {
                match ch.recv().await? {
                    Msg::Blob { hash, data } => {
                        if store.with(|s| s.put_blob_checked(&hash, &data)).is_ok() {
                            rep.received_blobs += 1;
                        }
                    }
                    Msg::Done => break,
                    _ => bail!("mong đợi Blob/Done"),
                }
            }
        } else {
            let Msg::BlobWant(want) = ch.recv().await? else { bail!("mong đợi BlobWant") };
            let st = store.with(|s| s.state())?;
            let allowed = visible_blobs(&st, &peer);
            for h in want.into_iter().filter(|h| allowed.contains(h) && store.with(|s| s.has_blob(h))) {
                let data = store.with(|s| s.get_blob(&h))?;
                ch.send(&Msg::Blob { hash: h, data }).await?;
                rep.sent_blobs += 1;
            }
            ch.send(&Msg::Done).await?;
        }
    }
    Ok(rep)
}

/// Phiên giữ mở: hễ một bên có gì mới thì đồng bộ lại. Kết thúc (lỗi) khi mất kết nối.
/// `changed` là bộ đếm thay đổi của máy này, `report` gọi sau mỗi lượt, `pause` là nhịp hỏi.
pub async fn session<L: Link, S: StoreAccess>(
    link: L,
    store: &S,
    me: &Identity,
    initiator: bool,
    changed: impl Fn() -> u64,
    report: impl Fn(&Report),
    pause: impl AsyncFn(),
) -> Result<()> {
    let (mut ch, hash) = handshake(link, initiator).await?;
    let mut seen = changed();
    report(&exchange(&mut ch, store, me, &hash, initiator, None).await?);
    loop {
        if initiator {
            pause().await;
            ch.send(&Msg::Ping).await?;
            let Msg::Pong { changed: theirs } = ch.recv().await? else { bail!("mong đợi Pong") };
            let now = changed();
            if theirs || now != seen {
                seen = now;
                report(&exchange(&mut ch, store, me, &hash, true, None).await?);
            }
        } else {
            match ch.recv().await? {
                Msg::Ping => ch.send(&Msg::Pong { changed: changed() != seen }).await?,
                hello => {
                    seen = changed();
                    report(&exchange(&mut ch, store, me, &hash, false, Some(hello)).await?);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use badminton_core::event::{MatchResult, Mode, PhotoRef};
    use scoring::{Format, Kind, Team};
    use std::net::TcpListener;
    use std::path::PathBuf;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("badminton-sync-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    struct Node {
        store: Store,
        id: Identity,
    }

    fn node(name: &str) -> Node {
        let mut store = Store::open(&tmp(name)).unwrap();
        let id = store.create_identity(None, name, "🏸", "test").unwrap();
        Node { store, id }
    }

    /// Chạy một phiên đồng bộ giữa hai node qua TCP loopback.
    fn sync(a: &mut Node, b: &mut Node) -> (Report, Report) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        std::thread::scope(|s| {
            let bh = s.spawn(|| {
                let (tcp, _) = l.accept().unwrap();
                serve(tcp, &mut b.store, &b.id).unwrap()
            });
            let ra = sync_with(addr, &mut a.store, &a.id).unwrap();
            (ra, bh.join().unwrap())
        })
    }

    fn st(n: &Node) -> State {
        State::build(n.store.events().unwrap().iter())
    }

    #[test]
    fn befriend_over_lan_then_match_and_photos_propagate_with_permissions() {
        let mut a = node("a");
        let mut b = node("b");
        let mut c = node("c"); // bạn của B, không phải bạn của A
        let mut x = node("x"); // người lạ

        // A gặp B: A gửi lời mời kết bạn, đồng bộ, B chấp nhận, đồng bộ.
        let (ra, _) = sync(&mut a, &mut b);
        assert_eq!(ra.peer, Some(b.id.account()));
        assert_eq!(st(&a).name(&b.id.account()), "b", "nhận hồ sơ qua lời chào");
        a.store.append(&a.id, Body::FriendRequested { to: b.id.account() }).unwrap();
        sync(&mut a, &mut b);
        assert_eq!(st(&b).incoming_requests(&b.id.account()), vec![a.id.account()]);
        b.store.append(&b.id, Body::FriendAccepted { from: a.id.account() }).unwrap();
        sync(&mut b, &mut a);
        assert!(st(&a).are_friends(&a.id.account(), &b.id.account()));

        // B và C là bạn.
        sync(&mut b, &mut c);
        b.store.append(&b.id, Body::FriendRequested { to: c.id.account() }).unwrap();
        sync(&mut b, &mut c);
        c.store.append(&c.id, Body::FriendAccepted { from: b.id.account() }).unwrap();
        sync(&mut c, &mut b);

        // A tạo trận với B, chơi xong, đăng ảnh.
        let mid = badminton_core::event::new_match_id();
        a.store
            .append(
                &a.id,
                Body::MatchCreated {
                    match_id: mid.clone(),
                    kind: Kind::Singles,
                    ranked: false,
                    mode: Mode::Referee,
                    format: Format::bwf(Kind::Singles),
                    invited: vec![b.id.account()],
                    owner_plays: true,
                },
            )
            .unwrap();
        let (aa, bb) = (a.id.account(), b.id.account());
        for body in [
            Body::TeamsSet {
                match_id: mid.clone(),
                team_a: vec![aa],
                team_b: vec![bb],
                first_server: Team::A,
                server_player: 0,
                receiver_player: 0,
            },
            Body::MatchStarted { match_id: mid.clone() },
            Body::MatchFinished {
                match_id: mid.clone(),
                result: MatchResult { games: vec![(21, 15), (21, 18)], winner: Team::A, rallies: None },
            },
        ] {
            a.store.append(&a.id, body).unwrap();
        }
        let photo = a.store.put_blob(b"fake-jpeg-bytes").unwrap();
        a.store
            .append(
                &a.id,
                Body::PhotosPublished {
                    match_id: mid.clone(),
                    photos: vec![PhotoRef { hash: photo.clone(), t: 12.0, caption: "Chạy nhanh nhất".into() }],
                },
            )
            .unwrap();
        // Video gốc: chỉ ở máy A.
        let video = a.store.put_blob(b"raw-video").unwrap();

        let (ra, _) = sync(&mut a, &mut b);
        assert_eq!(ra.sent_blobs, 1);
        assert!(b.store.has_blob(&photo));
        assert!(!b.store.has_blob(&video), "video gốc không bao giờ được gửi");
        assert_eq!(st(&b).matches[&mid].phase, badminton_core::Phase::Confirmed);

        // B chuyển tiếp cho C (bạn của người chơi B) — C xem được trận và ảnh.
        sync(&mut b, &mut c);
        assert!(st(&c).matches.contains_key(&mid));
        assert!(c.store.has_blob(&photo));
        assert_eq!(st(&c).name(&aa), "a", "C thấy tên người chơi trong trận");

        // Người lạ X: không nhận được trận nào.
        let (_, _) = sync(&mut x, &mut a);
        let (_, _) = sync(&mut c, &mut x);
        let sx = st(&x);
        assert!(sx.matches.is_empty());
        assert!(!x.store.has_blob(&photo));
    }

    /// Người lạ cùng WiFi tự ghi tên mình vào trận xếp hạng → máy mình không nhận.
    #[test]
    fn stranger_cannot_put_me_in_a_match() {
        let (mut x, mut v) = (node("ke-la"), node("nan-nhan"));
        let mid = badminton_core::event::new_match_id();
        x.store
            .append(
                &x.id,
                Body::MatchCreated {
                    match_id: mid.clone(),
                    kind: Kind::Singles,
                    ranked: true,
                    mode: Mode::Referee,
                    format: Format::bwf(Kind::Singles),
                    invited: vec![v.id.account()],
                    owner_plays: true,
                },
            )
            .unwrap();
        sync(&mut x, &mut v);
        assert!(st(&v).matches.is_empty());
    }

    #[test]
    fn rejects_forged_device_proof() {
        let a = node("fa");
        let other = node("fb");
        let proof = device_proof(&other.store.events().unwrap(), &other.id).unwrap();
        let h = Hello {
            protocol: PROTOCOL,
            account: a.id.account(),
            sig: a.id.device.sign(b"hash"),
            device_proof: proof,
            profile: vec![],
        };
        assert!(check_hello(&h, b"hash").is_err());
    }

    struct Pipe<'a>(std::sync::mpsc::Sender<Vec<u8>>, std::sync::mpsc::Receiver<Vec<u8>>, &'a std::sync::atomic::AtomicU64);
    impl Link for Pipe<'_> {
        async fn send(&mut self, f: &[u8]) -> Result<()> {
            if self.2.load(std::sync::atomic::Ordering::SeqCst) == 1 {
                bail!("đã ngắt"); // test xong → coi như mất kết nối
            }
            Ok(self.0.send(f.to_vec())?)
        }
        async fn recv(&mut self) -> Result<Vec<u8>> {
            Ok(self.1.recv()?)
        }
    }
    struct Shared(std::sync::Mutex<Store>);
    impl StoreAccess for Shared {
        fn with<R>(&self, f: impl FnOnce(&mut Store) -> R) -> R {
            f(&mut self.0.lock().unwrap())
        }
    }

    /// Phiên giữ mở (bản web): thay đổi sau khi đã nối vẫn sang máy kia, cả hai chiều.
    #[test]
    fn open_session_streams_later_changes_both_ways() {
        use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
        use std::time::{Duration, Instant};
        let (a, b) = (node("sess-a"), node("sess-b"));
        let (ia, ib) = (a.id.clone(), b.id.clone());
        let (sa, sb) = (Shared(a.store.into()), Shared(b.store.into()));
        let (ca, cb) = (AtomicU64::new(0), AtomicU64::new(0));
        let (t1, r1) = std::sync::mpsc::channel();
        let (t2, r2) = std::sync::mpsc::channel();
        let stop = AtomicU64::new(0);
        let bump = |c: &AtomicU64, r: &Report| {
            if r.received_events > 0 {
                c.fetch_add(1, SeqCst);
            }
        };
        std::thread::scope(|s| {
            s.spawn(|| {
                let _ = tcp::block_on(session(
                    Pipe(t1, r2, &stop), &sa, &ia, true, || ca.load(SeqCst), |r| bump(&ca, r),
                    async || {
                        std::thread::sleep(Duration::from_millis(5));
                    },
                ));
            });
            s.spawn(|| {
                let _ = tcp::block_on(session(
                    Pipe(t2, r1, &stop), &sb, &ib, false, || cb.load(SeqCst), |r| bump(&cb, r), async || {},
                ));
            });
            let wait = |f: &dyn Fn() -> bool| {
                let t = Instant::now();
                while !f() {
                    assert!(t.elapsed() < Duration::from_secs(20), "không đồng bộ được");
                    std::thread::sleep(Duration::from_millis(5));
                }
            };
            let state = |x: &Shared| State::build(x.with(|s| s.events().unwrap()).iter());
            wait(&|| state(&sa).name(&ib.account()) == "sess-b");
            sa.with(|s| s.append(&ia, Body::FriendRequested { to: ib.account() }).unwrap());
            ca.fetch_add(1, SeqCst);
            wait(&|| state(&sb).incoming_requests(&ib.account()).len() == 1);
            sb.with(|s| s.append(&ib, Body::FriendAccepted { from: ia.account() }).unwrap());
            cb.fetch_add(1, SeqCst);
            wait(&|| state(&sa).are_friends(&ia.account(), &ib.account()));
            stop.store(1, SeqCst);
        });
    }

    fn singles(owner: &Node, invited: Vec<AccountId>, owner_plays: bool, mid: &str) -> Vec<Body> {
        let mut p = invited.clone();
        if owner_plays {
            p.insert(0, owner.id.account());
        }
        vec![
            Body::MatchCreated { match_id: mid.into(), kind: Kind::Singles, ranked: true, mode: Mode::Referee, format: Format::bwf(Kind::Singles), invited, owner_plays },
            Body::TeamsSet { match_id: mid.into(), team_a: vec![p[0]], team_b: vec![p[1]], first_server: Team::A, server_player: 0, receiver_player: 0 },
            Body::MatchStarted { match_id: mid.into() },
            Body::MatchFinished { match_id: mid.into(), result: MatchResult { games: vec![(21, 15), (21, 18)], winner: Team::A, rallies: None } },
        ]
    }

    fn befriend(a: &mut Node, b: &mut Node) {
        let e = [
            a.store.append(&a.id, Body::FriendRequested { to: b.id.account() }).unwrap(),
            b.store.append(&b.id, Body::FriendAccepted { from: a.id.account() }).unwrap(),
        ];
        for x in &e {
            a.store.insert(x).unwrap();
            b.store.insert(x).unwrap();
        }
    }

    /// Người lạ cùng WiFi làm "trọng tài" một trận bịa giữa hai người bạn của mình: ELO bạn không được đổi.
    #[test]
    fn stranger_cannot_invent_a_match_between_my_friends() {
        let (mut x, mut me, mut a, mut b) = (node("la"), node("minh"), node("ban1"), node("ban2"));
        befriend(&mut me, &mut a);
        befriend(&mut me, &mut b);
        for body in singles(&x, vec![a.id.account(), b.id.account()], false, "gia") {
            x.store.append(&x.id, body).unwrap();
        }
        // Máy kẻ lạ là bản app bị sửa nên gửi thẳng, không theo luật "chỉ gửi cái bên kia được xem".
        let evs = x.store.events().unwrap();
        take(&mut me.store, &me.id.account(), evs, Some(&x.id.account())).unwrap();
        assert!(st(&me).ledger(&a.id.account(), Kind::Singles).is_empty());
        // Trận do chính bạn mình ghi thì vẫn nhận như cũ.
        befriend(&mut a, &mut b);
        for body in singles(&a, vec![b.id.account()], true, "that") {
            a.store.append(&a.id, body).unwrap();
        }
        sync(&mut a, &mut me);
        assert_eq!(st(&me).ledger(&b.id.account(), Kind::Singles).len(), 1);
    }

    /// Đọc từ trạm là mới nhất trước: trận tới trước lời kết bạn của chủ trận thì không được mất.
    #[test]
    fn match_arriving_before_the_friendship_is_kept() {
        let (mut a, mut b) = (node("som-a"), node("som-b"));
        let me = b.id.account();
        for body in singles(&a, vec![me], true, "m") {
            a.store.append(&a.id, body).unwrap();
        }
        let game = a.store.events().unwrap();
        let ask = a.store.append(&a.id, Body::FriendRequested { to: me }).unwrap();
        let yes = b.store.append(&b.id, Body::FriendAccepted { from: a.id.account() }).unwrap();
        let (_, held) = take(&mut b.store, &me, game, None).unwrap();
        assert!(st(&b).matches.is_empty(), "chưa là bạn thì chưa nhận");
        assert_eq!(held.len(), 1);
        accept(&mut b.store, &me, vec![ask, yes].into_iter().chain(held).collect()).unwrap();
        assert_eq!(st(&b).ledger(&me, Kind::Singles).len(), 1);
    }

    /// Hai máy cùng lúc nối vào nhau (cùng vừa lưu trận): không chờ nhau tới hết giờ, và trong lúc nối
    /// giao diện vẫn đọc được kho.
    #[test]
    fn two_machines_calling_each_other_do_not_freeze() {
        use std::sync::{Barrier, Mutex};
        use std::time::{Duration, Instant};
        let (a, b) = (node("goi-a"), node("goi-b"));
        let (la, lb) = (TcpListener::bind("127.0.0.1:0").unwrap(), TcpListener::bind("127.0.0.1:0").unwrap());
        let (aa, ab) = (la.local_addr().unwrap(), lb.local_addr().unwrap());
        let (sa, sb) = (Shared(Mutex::new(a.store)), Shared(Mutex::new(b.store)));
        let gate = Barrier::new(2);
        let t = Instant::now();
        std::thread::scope(|s| {
            for (l, store, id, to) in [(la, &sa, &a.id, ab), (lb, &sb, &b.id, aa)] {
                s.spawn(move || {
                    let (tcp, _) = l.accept().unwrap();
                    serve_shared(tcp, store, id).unwrap();
                });
                let gate = &gate;
                s.spawn(move || {
                    gate.wait();
                    sync_shared(to, store, id).unwrap();
                });
            }
        });
        assert!(t.elapsed() < Duration::from_secs(5), "hai máy khoá nhau {:?}", t.elapsed());
    }
}
