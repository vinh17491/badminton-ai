//! Đồng bộ ngang hàng trong cùng WiFi, không server (LOCAL_FIRST 2.4, 10.5).
//!
//! - **Tìm nhau:** gói UDP broadcast trong mạng nội bộ (cổng 47474), chỉ là gợi ý.
//! - **Kết nối:** TCP + mã hoá Noise (NN, ChaCha20-Poly1305). Mỗi bên ký mã băm bắt tay bằng
//!   khoá thiết bị và gửi bằng chứng thiết bị (sự kiện DeviceAdded ký bởi khoá gốc) →
//!   biết chắc đang nói chuyện với tài khoản nào, chống giả mạo/nghe lén.
//! - **Trao đổi:** mỗi bên chỉ gửi sự kiện mà bên kia ĐƯỢC PHÉP xem; rồi ảnh của các trận đó.
//!   Video gốc không bao giờ được gửi.

pub mod discovery;

use anyhow::{Context, Result, anyhow, bail};
use badminton_core::event::{Body, Event};
use badminton_core::identity::{AccountId, Identity, Sig};
use badminton_core::state::State;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;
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
}

struct Channel {
    tcp: TcpStream,
    noise: snow::TransportState,
}

fn write_frame(tcp: &mut TcpStream, data: &[u8]) -> Result<()> {
    tcp.write_all(&(data.len() as u16).to_be_bytes())?;
    tcp.write_all(data)?;
    Ok(())
}

fn read_frame(tcp: &mut TcpStream) -> Result<Vec<u8>> {
    let mut l = [0u8; 2];
    tcp.read_exact(&mut l)?;
    let mut buf = vec![0u8; u16::from_be_bytes(l) as usize];
    tcp.read_exact(&mut buf)?;
    Ok(buf)
}

impl Channel {
    fn send_raw(&mut self, bytes: &[u8]) -> Result<()> {
        let mut out = vec![0u8; MAX_FRAME];
        let header = (bytes.len() as u32).to_be_bytes();
        let n = self.noise.write_message(&header, &mut out)?;
        write_frame(&mut self.tcp, &out[..n])?;
        for chunk in bytes.chunks(CHUNK) {
            let n = self.noise.write_message(chunk, &mut out)?;
            write_frame(&mut self.tcp, &out[..n])?;
        }
        Ok(())
    }

    fn recv_raw(&mut self) -> Result<Vec<u8>> {
        let mut plain = vec![0u8; MAX_FRAME];
        let f = read_frame(&mut self.tcp)?;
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
            let f = read_frame(&mut self.tcp)?;
            let n = self.noise.read_message(&f, &mut plain)?;
            msg.extend_from_slice(&plain[..n]);
        }
        if msg.len() != total {
            bail!("độ dài tin nhắn sai");
        }
        Ok(msg)
    }

    fn send(&mut self, m: &Msg) -> Result<()> {
        self.send_raw(&serde_json::to_vec(m)?)
    }

    fn recv(&mut self) -> Result<Msg> {
        Ok(serde_json::from_slice(&self.recv_raw()?)?)
    }
}

/// Bắt tay Noise; trả về kênh mã hoá + mã băm bắt tay (để ký xác thực).
fn handshake(mut tcp: TcpStream, initiator: bool) -> Result<(Channel, Vec<u8>)> {
    tcp.set_read_timeout(Some(Duration::from_secs(20)))?;
    tcp.set_write_timeout(Some(Duration::from_secs(20)))?;
    tcp.set_nodelay(true)?;
    let b = snow::Builder::new(NOISE.parse()?);
    let mut hs = if initiator { b.build_initiator()? } else { b.build_responder()? };
    let mut buf = vec![0u8; MAX_FRAME];
    let mut tmp = vec![0u8; MAX_FRAME];
    if initiator {
        let n = hs.write_message(&[], &mut buf)?;
        write_frame(&mut tcp, &buf[..n])?;
        let f = read_frame(&mut tcp)?;
        hs.read_message(&f, &mut tmp)?;
    } else {
        let f = read_frame(&mut tcp)?;
        hs.read_message(&f, &mut tmp)?;
        let n = hs.write_message(&[], &mut buf)?;
        write_frame(&mut tcp, &buf[..n])?;
    }
    let hash = hs.get_handshake_hash().to_vec();
    Ok((Channel { tcp, noise: hs.into_transport_mode()? }, hash))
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

fn exchange(ch: &mut Channel, store: &mut Store, me: &Identity, hs_hash: &[u8], initiator: bool) -> Result<Report> {
    let mine = store.events()?;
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
        ch.send(&Msg::Hello(Box::new(hello)))?;
        ch.recv()?
    } else {
        let h = ch.recv()?;
        ch.send(&Msg::Hello(Box::new(hello)))?;
        h
    };
    let Msg::Hello(ph) = peer_hello else { bail!("bên kia không chào hỏi đúng") };
    let peer = check_hello(&ph, hs_hash)?;
    let mut rep = Report { peer: Some(peer), ..Default::default() };
    // Lưu bằng chứng thiết bị + hồ sơ của bên kia (đã kiểm chữ ký trong insert).
    for e in std::iter::once(&ph.device_proof).chain(ph.profile.iter()) {
        if e.author() == peer && store.insert(e)? {
            rep.received_events += 1;
        }
    }

    // Hai lượt: người khởi tạo gửi trước, rồi đổi vai.
    for turn in 0..2 {
        let sending = (turn == 0) == initiator;
        if sending {
            let all = store.events()?;
            let st = State::build(all.iter());
            let offer: Vec<&Event> = all.iter().filter(|e| visible_to(&st, e, &peer)).collect();
            ch.send(&Msg::Inventory(offer.iter().map(|e| e.id.clone()).collect()))?;
            let Msg::Want(want) = ch.recv()? else { bail!("mong đợi Want") };
            let want: HashSet<String> = want.into_iter().collect();
            let send: Vec<Event> = offer.into_iter().filter(|e| want.contains(&e.id)).cloned().collect();
            rep.sent_events += send.len();
            ch.send(&Msg::Events(send))?;
        } else {
            let Msg::Inventory(inv) = ch.recv()? else { bail!("mong đợi Inventory") };
            let mut want = Vec::new();
            for id in inv {
                if !store.has_event(&id)? {
                    want.push(id);
                }
            }
            ch.send(&Msg::Want(want))?;
            let Msg::Events(evs) = ch.recv()? else { bail!("mong đợi Events") };
            for e in &evs {
                // Sự kiện sai chữ ký bị bỏ, không làm hỏng cả phiên.
                if let Ok(true) = store.insert(e) {
                    rep.received_events += 1;
                }
            }
        }
    }

    // Ảnh: mỗi bên xin những ảnh mình thiếu trong các trận mình xem được.
    for turn in 0..2 {
        let asking = (turn == 0) == initiator;
        if asking {
            let st = State::build(store.events()?.iter());
            let need: Vec<String> =
                visible_blobs(&st, &me.account()).into_iter().filter(|h| !store.has_blob(h)).collect();
            ch.send(&Msg::BlobWant(need))?;
            loop {
                match ch.recv()? {
                    Msg::Blob { hash, data } => {
                        if store.put_blob_checked(&hash, &data).is_ok() {
                            rep.received_blobs += 1;
                        }
                    }
                    Msg::Done => break,
                    _ => bail!("mong đợi Blob/Done"),
                }
            }
        } else {
            let Msg::BlobWant(want) = ch.recv()? else { bail!("mong đợi BlobWant") };
            let st = State::build(store.events()?.iter());
            let allowed = visible_blobs(&st, &peer);
            for h in want.into_iter().filter(|h| allowed.contains(h) && store.has_blob(h)) {
                let data = store.get_blob(&h)?;
                ch.send(&Msg::Blob { hash: h, data })?;
                rep.sent_blobs += 1;
            }
            ch.send(&Msg::Done)?;
        }
    }
    Ok(rep)
}

/// Chủ động đồng bộ với một máy ở địa chỉ `addr`.
pub fn sync_with(addr: SocketAddr, store: &mut Store, me: &Identity) -> Result<Report> {
    let tcp = TcpStream::connect_timeout(&addr, Duration::from_secs(5)).with_context(|| format!("kết nối {addr}"))?;
    let (mut ch, hash) = handshake(tcp, true)?;
    exchange(&mut ch, store, me, &hash, true)
}

/// Phục vụ một kết nối đến (gọi từ vòng lặp `TcpListener::accept`).
pub fn serve(tcp: TcpStream, store: &mut Store, me: &Identity) -> Result<Report> {
    let (mut ch, hash) = handshake(tcp, false)?;
    exchange(&mut ch, store, me, &hash, false)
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
        sync(&mut a, &mut b);
        b.store.append(&b.id, Body::InviteAccepted { match_id: mid.clone() }).unwrap();
        sync(&mut b, &mut a);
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
        assert_eq!(st(&b).matches[&mid].phase, badminton_core::Phase::WaitingConfirm);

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
}
