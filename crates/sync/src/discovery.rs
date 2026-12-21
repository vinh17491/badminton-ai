//! Tìm máy cùng WiFi bằng UDP broadcast. Gói tin chỉ là GỢI Ý (tên, cổng); danh tính thật
//! được xác minh bằng chữ ký khi kết nối TCP.

use serde::{Deserialize, Serialize};
use socket2::{Domain, Protocol, Socket, Type};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::time::Duration;

pub const PORT: u16 = 47474;
const MAGIC: &str = "badminton-ai/1";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Announce {
    pub magic: String,
    pub account: String,
    pub device: String,
    pub name: String,
    pub tcp_port: u16,
}

impl Announce {
    pub fn new(account: String, device: String, name: String, tcp_port: u16) -> Self {
        Self { magic: MAGIC.into(), account, device, name, tcp_port }
    }
}

/// Ổ cắm UDP nghe broadcast (cho phép nhiều app trên cùng máy cùng nghe).
pub fn listener() -> std::io::Result<UdpSocket> {
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    s.set_reuse_address(true)?;
    s.set_broadcast(true)?;
    s.bind(&SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, PORT)).into())?;
    let u: UdpSocket = s.into();
    u.set_read_timeout(Some(Duration::from_millis(500)))?;
    Ok(u)
}

/// Gửi lời chào ra mạng nội bộ (broadcast + loopback để thử trên cùng máy).
pub fn announce(a: &Announce) -> std::io::Result<()> {
    let s = UdpSocket::bind("0.0.0.0:0")?;
    s.set_broadcast(true)?;
    let msg = serde_json::to_vec(a).unwrap_or_default();
    let _ = s.send_to(&msg, (Ipv4Addr::BROADCAST, PORT));
    let _ = s.send_to(&msg, (Ipv4Addr::LOCALHOST, PORT));
    Ok(())
}

/// Đọc một lời chào (hết thời gian chờ → None). Trả về lời chào + địa chỉ TCP của máy đó.
pub fn receive(sock: &UdpSocket) -> Option<(Announce, SocketAddr)> {
    let mut buf = [0u8; 2048];
    let (n, from) = sock.recv_from(&mut buf).ok()?;
    let a: Announce = serde_json::from_slice(&buf[..n]).ok()?;
    if a.magic != MAGIC {
        return None;
    }
    let addr = SocketAddr::new(from.ip(), a.tcp_port);
    Some((a, addr))
}
