#![forbid(unsafe_code)]
use http_body_util::Full;
use hyper::{
    Request, Response,
    body::{Bytes, Incoming},
};
use hyper_util::rt::{TokioExecutor, TokioIo};
use std::{io, pin::Pin, sync::Arc, time::Duration};
use tokio::sync::{mpsc, oneshot};
pub use {compio, hyper, quinn, tokio};
type Job = Box<dyn FnOnce() -> Pin<Box<dyn Future<Output = ()>>> + Send>;
#[derive(Clone)]
pub struct Shards(Arc<Vec<mpsc::Sender<Job>>>);
impl Shards {
    /// Create one Compio runtime per selected logical processor, before starting traffic.
    pub fn new(count: usize, depth: usize) -> io::Result<Self> {
        let cores = core_affinity::get_core_ids().ok_or(io::ErrorKind::Unsupported)?;
        if count == 0 || count > cores.len() || !(1..=4096).contains(&depth) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut workers = vec![];
        for core in cores.into_iter().take(count) {
            let (tx, mut rx) = mpsc::channel::<Job>(depth);
            let (ready, started) = std::sync::mpsc::sync_channel(1);
            std::thread::Builder::new()
                .name(format!("rnextio-{}", core.id))
                .spawn(move || {
                    if !core_affinity::set_for_current(core) {
                        let _ = ready.send(Err(io::ErrorKind::Unsupported.into()));
                        return;
                    }
                    let rt = match compio::runtime::Runtime::new() {
                        Ok(rt) => rt,
                        Err(e) => {
                            let _ = ready.send(Err(e));
                            return;
                        }
                    };
                    let _ = ready.send(Ok(()));
                    rt.block_on(async move {
                        while let Some(job) = rx.recv().await {
                            job().await
                        }
                    });
                })?;
            started.recv().map_err(io::Error::other)??;
            workers.push(tx);
        }
        Ok(Self(Arc::new(workers)))
    }
    /// FIFO per shard. Pending jobs are skipped when their caller has gone away.
    pub async fn run<T, F, Fut>(&self, key: u64, job: F) -> io::Result<T>
    where
        T: Send + 'static,
        F: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = T> + 'static,
    {
        let (tx, rx) = oneshot::channel();
        self.0[key as usize % self.0.len()]
            .try_send(Box::new(move || {
                Box::pin(async move {
                    if !tx.is_closed() {
                        let _ = tx.send(job().await);
                    }
                })
            }))
            .map_err(|e| match e {
                mpsc::error::TrySendError::Full(_) => io::ErrorKind::WouldBlock,
                mpsc::error::TrySendError::Closed(_) => io::ErrorKind::BrokenPipe,
            })?;
        rx.await.map_err(io::Error::other)
    }
}
#[derive(Clone, Copy)]
pub enum Http {
    H1,
    H2,
}
/// Provide a negotiated TLS stream for external traffic.
pub async fn serve<I, F, Fut>(io: I, protocol: Http, handler: F) -> hyper::Result<()>
where
    I: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
    F: Fn(Request<Incoming>) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<Response<Full<Bytes>>, std::convert::Infallible>> + Send + 'static,
{
    let service = hyper::service::service_fn(handler);
    let stream = TokioIo::new(io);
    match protocol {
        Http::H1 => {
            hyper::server::conn::http1::Builder::new()
                .timer(hyper_util::rt::TokioTimer::new())
                .header_read_timeout(Duration::from_secs(5))
                .max_buf_size(32768)
                .serve_connection(stream, service)
                .await
        }
        Http::H2 => {
            hyper::server::conn::http2::Builder::new(TokioExecutor::new())
                .max_concurrent_streams(64)
                .max_header_list_size(16384)
                .serve_connection(stream, service)
                .await
        }
    }
}
/// Only use authenticated connections supplied by the application.
pub async fn receive_live<T, F, Fut>(
    conn: &quinn::Connection,
    pool: &Shards,
    key: u64,
    handle: F,
) -> io::Result<T>
where
    T: Send + 'static,
    F: FnOnce(Bytes) -> Fut + Send + 'static,
    Fut: Future<Output = T> + 'static,
{
    let data = tokio::time::timeout(Duration::from_secs(2), conn.read_datagram()).await??;
    check_datagram(&data, Some(1200))?;
    pool.run(key, move || handle(data)).await
}
pub fn send_live(conn: &quinn::Connection, data: Bytes) -> io::Result<()> {
    check_datagram(&data, conn.max_datagram_size())?;
    conn.send_datagram(data).map_err(io::Error::other)
}
pub fn check_datagram(data: &[u8], limit: Option<usize>) -> io::Result<()> {
    if data.is_empty() || data.len() > limit.ok_or(io::ErrorKind::Unsupported)?.min(1200) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(())
}
#[test]
fn sizes() {
    assert!(check_datagram(&[0; 960], Some(1100)).is_ok());
    assert!(check_datagram(&[0; 1920], Some(2000)).is_err());
    assert!(check_datagram(&[0; 960], Some(900)).is_err());
    assert!(check_datagram(&[0; 960], None).is_err());
}
pub mod media;
/// Nonblocking socket bound to IPv4 loopback. Pass authenticated Quinn connections for WAN traffic.
pub struct LocalPort(std::net::UdpSocket);
impl LocalPort {
    pub fn open() -> io::Result<Self> {
        let socket = std::net::UdpSocket::bind((std::net::Ipv4Addr::LOCALHOST, 0))?;
        socket.set_nonblocking(true)?;
        Ok(Self(socket))
    }
    pub fn port(&self) -> io::Result<u16> {
        Ok(self.0.local_addr()?.port())
    }
    pub fn send(&self, dest: u16, data: &[u8]) -> io::Result<usize> {
        check_datagram(data, Some(1200))?;
        self.0.send_to(data, (std::net::Ipv4Addr::LOCALHOST, dest))
    }
    pub fn recv(&self, buf: &mut [u8; 1201]) -> io::Result<usize> {
        let (n, peer) = self.0.recv_from(buf)?;
        if !peer.ip().is_loopback() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        check_datagram(&buf[..n], Some(1200))?;
        Ok(n)
    }
}
