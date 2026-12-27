//! Đường truyền TCP (máy tính, Android, iOS). Đọc/ghi chặn luồng nên future luôn xong ngay.

use crate::{Link, Report, StoreAccess, exchange, handshake};
use anyhow::{Context as _, Result};
use badminton_core::identity::Identity;
use std::cell::RefCell;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::task::{Context, Poll, Waker};
use std::time::Duration;
use store::Store;

pub(crate) fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = std::pin::pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::yield_now();
    }
}

struct Tcp(TcpStream);

impl Tcp {
    fn new(tcp: TcpStream) -> Result<Self> {
        tcp.set_read_timeout(Some(Duration::from_secs(20)))?;
        tcp.set_write_timeout(Some(Duration::from_secs(20)))?;
        tcp.set_nodelay(true)?;
        Ok(Self(tcp))
    }
}

impl Link for Tcp {
    async fn send(&mut self, data: &[u8]) -> Result<()> {
        self.0.write_all(&(data.len() as u16).to_be_bytes())?;
        self.0.write_all(data)?;
        Ok(())
    }
    async fn recv(&mut self) -> Result<Vec<u8>> {
        let mut l = [0u8; 2];
        self.0.read_exact(&mut l)?;
        let mut buf = vec![0u8; u16::from_be_bytes(l) as usize];
        self.0.read_exact(&mut buf)?;
        Ok(buf)
    }
}

struct Exclusive<'a>(RefCell<&'a mut Store>);

impl StoreAccess for Exclusive<'_> {
    fn with<R>(&self, f: impl FnOnce(&mut Store) -> R) -> R {
        f(&mut self.0.borrow_mut())
    }
}

fn run<S: StoreAccess>(tcp: TcpStream, store: &S, me: &Identity, initiator: bool) -> Result<Report> {
    block_on(async {
        let (mut ch, hash) = handshake(Tcp::new(tcp)?, initiator).await?;
        exchange(&mut ch, store, me, &hash, initiator, None).await
    })
}

/// Chủ động đồng bộ với một máy ở địa chỉ `addr`.
pub fn sync_with(addr: SocketAddr, store: &mut Store, me: &Identity) -> Result<Report> {
    sync_shared(addr, &Exclusive(RefCell::new(store)), me)
}

/// Như `sync_with` nhưng chỉ mượn kho từng lúc: chờ mạng không làm giao diện đứng, và hai máy gọi nhau
/// cùng lúc không khoá nhau.
pub fn sync_shared<S: StoreAccess>(addr: SocketAddr, store: &S, me: &Identity) -> Result<Report> {
    let tcp = TcpStream::connect_timeout(&addr, Duration::from_secs(5)).with_context(|| format!("kết nối {addr}"))?;
    run(tcp, store, me, true)
}

/// Phục vụ một kết nối đến (gọi từ vòng lặp `TcpListener::accept`).
pub fn serve(tcp: TcpStream, store: &mut Store, me: &Identity) -> Result<Report> {
    serve_shared(tcp, &Exclusive(RefCell::new(store)), me)
}

pub fn serve_shared<S: StoreAccess>(tcp: TcpStream, store: &S, me: &Identity) -> Result<Report> {
    run(tcp, store, me, false)
}
