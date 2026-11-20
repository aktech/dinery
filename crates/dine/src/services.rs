//! dined's end of a sandbox's host services pipe (`dine-guest services`):
//! each connection the guest opens is handed, as an in-memory stream, to
//! the service for its port. Everything on the pipe comes from the guest
//! and is checked: a bad frame ends the pipe.

use dine_proto::mux::{self, Frame};
use std::collections::HashMap;
use std::future::Future;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream, WriteHalf};

/// The most connections one sandbox holds open at once.
pub const MAX_CONNS: usize = 256;
const BUFFER: usize = 256 * 1024;

/// Serves the pipe until the guest closes it. `handler` gets each
/// connection with the port it came in on, and serves it until done.
pub async fn serve<R, W, F, Fut>(from_guest: R, to_guest: W, handler: F) -> std::io::Result<()>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin + Send + 'static,
    F: Fn(u16, DuplexStream) -> Fut,
    Fut: Future<Output = ()> + Send + 'static,
{
    serve_until(from_guest, to_guest, std::future::pending(), handler).await
}

/// `serve`, telling the guest once `detach` is done that this dined takes
/// no new connection (it is stopping); those it carries go on.
pub async fn serve_until<R, W, D, F, Fut>(
    mut from_guest: R,
    mut to_guest: W,
    detach: D,
    handler: F,
) -> std::io::Result<()>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin + Send + 'static,
    D: Future<Output = ()> + Send + 'static,
    F: Fn(u16, DuplexStream) -> Fut,
    Fut: Future<Output = ()> + Send + 'static,
{
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Frame>(64);
    let detacher = tokio::spawn({
        let tx = tx.clone();
        async move {
            detach.await;
            let _ = tx.send(Frame::Detach).await;
        }
    });
    let _detacher = AbortOnDrop(detacher);
    let writer = tokio::spawn(async move {
        while let Some(f) = rx.recv().await {
            if to_guest.write_all(&mux::encode(&f)).await.is_err() {
                return;
            }
            if rx.is_empty() && to_guest.flush().await.is_err() {
                return;
            }
        }
    });
    let mut conns: HashMap<u32, WriteHalf<DuplexStream>> = HashMap::new();
    let mut dec = mux::Decoder::default();
    let mut buf = vec![0u8; 64 * 1024];
    let result = 'pipe: loop {
        let n = match from_guest.read(&mut buf).await {
            Ok(0) => break Ok(()),
            Ok(n) => n,
            Err(e) => break Err(e),
        };
        dec.push(&buf[..n]);
        loop {
            let f = match dec.next_frame() {
                Ok(Some(f)) => f,
                Ok(None) => break,
                Err(e) => break 'pipe Err(std::io::Error::new(std::io::ErrorKind::InvalidData, e)),
            };
            match f {
                Frame::Open { conn, port } => {
                    if conns.contains_key(&conn) || conns.len() >= MAX_CONNS {
                        let _ = tx.send(Frame::Close { conn }).await;
                        continue;
                    }
                    let (mine, theirs) = tokio::io::duplex(BUFFER);
                    let (r, w) = tokio::io::split(mine);
                    conns.insert(conn, w);
                    tokio::spawn(handler(port, theirs));
                    tokio::spawn(down(r, conn, tx.clone()));
                }
                Frame::Data { conn, data } => {
                    if let Some(w) = conns.get_mut(&conn)
                        && w.write_all(&data).await.is_err()
                    {
                        conns.remove(&conn);
                    }
                }
                Frame::Close { conn } => {
                    if let Some(mut w) = conns.remove(&conn) {
                        let _ = w.shutdown().await;
                    }
                }
                // Only dined detaches.
                Frame::Detach => {}
            }
        }
    };
    // Every service sees its connection end; the writer stops once they
    // have all let go of the pipe.
    for (_, mut w) in conns {
        let _ = w.shutdown().await;
    }
    drop((tx, writer));
    result
}

struct AbortOnDrop(tokio::task::JoinHandle<()>);
impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Carries what the service writes back to the guest.
async fn down(
    mut r: tokio::io::ReadHalf<DuplexStream>,
    conn: u32,
    tx: tokio::sync::mpsc::Sender<Frame>,
) {
    let mut buf = vec![0u8; mux::MAX_DATA];
    loop {
        match r.read(&mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let f = Frame::Data {
                    conn,
                    data: buf[..n].to_vec(),
                };
                if tx.send(f).await.is_err() {
                    return;
                }
            }
        }
    }
    let _ = tx.send(Frame::Close { conn }).await;
}
