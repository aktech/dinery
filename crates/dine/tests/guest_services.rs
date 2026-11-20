//! Host services: dine-guest listens on loopback ports in the sandbox and
//! carries each connection up one pipe to dined, which hands it to the
//! service for that port. Driven end to end with dine-guest's listener on
//! one side of a socket pair and dined's side on the other.

use std::net::TcpListener as StdListener;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::net::TcpStream;

const ECHO: u16 = 7480;
const HELLO: u16 = 7481;

/// Starts both ends; returns the guest's address for each service.
fn start() -> (String, String, std::thread::JoinHandle<std::io::Result<()>>) {
    let (guest, host) = std::os::unix::net::UnixStream::pair().unwrap();
    let echo = StdListener::bind("127.0.0.1:0").unwrap();
    let hello = StdListener::bind("127.0.0.1:0").unwrap();
    let (ea, ha) = (
        echo.local_addr().unwrap().to_string(),
        hello.local_addr().unwrap().to_string(),
    );
    let gr = guest.try_clone().unwrap();
    let guest_side = std::thread::spawn(move || {
        dine_guest::services::serve(vec![(ECHO, echo), (HELLO, hello)], gr, guest)
    });
    dined_side(host);
    (ea, ha, guest_side)
}

/// dined's end of one pipe: ECHO echoes, HELLO says hello.
fn dined_side(
    host: std::os::unix::net::UnixStream,
) -> tokio::task::JoinHandle<std::io::Result<()>> {
    dined_side_until(host, std::future::pending())
}

/// The same, detaching once `detach` is done: a dined stopping.
fn dined_side_until(
    host: std::os::unix::net::UnixStream,
    detach: impl std::future::Future<Output = ()> + Send + 'static,
) -> tokio::task::JoinHandle<std::io::Result<()>> {
    host.set_nonblocking(true).unwrap();
    let host = tokio::net::UnixStream::from_std(host).unwrap();
    let (r, w) = host.into_split();
    tokio::spawn(dine::services::serve_until(
        r,
        w,
        detach,
        |port, mut io: DuplexStream| async move {
            match port {
                ECHO => {
                    let mut buf = vec![0u8; 8192];
                    loop {
                        let n = io.read(&mut buf).await.unwrap_or(0);
                        if n == 0 {
                            let _ = io.shutdown().await;
                            return;
                        }
                        if io.write_all(&buf[..n]).await.is_err() {
                            return;
                        }
                    }
                }
                HELLO => {
                    let _ = io.write_all(b"hello").await;
                    let _ = io.shutdown().await;
                }
                _ => {}
            }
        },
    ))
}

/// A keeper holding an echo port, waiting `wait` for a pipe; its address.
fn keeper(wait: Duration) -> (std::sync::Arc<dine_guest::services::Keeper>, String) {
    let l = StdListener::bind("127.0.0.1:0").unwrap();
    let at = l.local_addr().unwrap().to_string();
    (dine_guest::services::Keeper::new(vec![(ECHO, l)], wait), at)
}

/// Attaches a new dined end to the keeper, as `dine-guest services attach`
/// does. Shutting the returned socket down is dined dying.
fn attach(k: &std::sync::Arc<dine_guest::services::Keeper>) -> std::os::unix::net::UnixStream {
    let (guest, host) = std::os::unix::net::UnixStream::pair().unwrap();
    let k = k.clone();
    std::thread::spawn(move || {
        let r = guest.try_clone().unwrap();
        k.attach(r, guest)
    });
    let dined = host.try_clone().unwrap();
    dined_side(host);
    dined
}

async fn echoes(c: &mut TcpStream, what: &[u8]) {
    c.write_all(what).await.unwrap();
    let mut b = vec![0u8; what.len()];
    tokio::time::timeout(Duration::from_secs(10), c.read_exact(&mut b))
        .await
        .expect("no echo")
        .unwrap();
    assert_eq!(b, what);
}

#[tokio::test]
async fn connections_reach_the_service_for_their_port() {
    let (echo, hello, _g) = start();
    let mut c = TcpStream::connect(&hello).await.unwrap();
    let mut got = String::new();
    c.read_to_string(&mut got).await.unwrap();
    assert_eq!(got, "hello");

    let mut c = TcpStream::connect(&echo).await.unwrap();
    c.write_all(b"ping").await.unwrap();
    let mut b = [0u8; 4];
    c.read_exact(&mut b).await.unwrap();
    assert_eq!(&b, b"ping");
}

#[tokio::test]
async fn many_connections_at_once_keep_their_bytes_apart() {
    let (echo, _, _g) = start();
    let mut tasks = Vec::new();
    for i in 0..24u8 {
        let echo = echo.clone();
        tasks.push(tokio::spawn(async move {
            let data: Vec<u8> = (0..300_000u32).map(|n| (n as u8) ^ i).collect();
            let c = TcpStream::connect(&echo).await.unwrap();
            let (mut r, mut w) = c.into_split();
            let d = data.clone();
            let writer = tokio::spawn(async move {
                w.write_all(&d).await.unwrap();
                w.shutdown().await.unwrap();
            });
            let mut back = Vec::new();
            r.read_to_end(&mut back).await.unwrap();
            writer.await.unwrap();
            assert!(back == data, "connection {i} got other bytes back");
        }));
    }
    for t in tasks {
        tokio::time::timeout(Duration::from_secs(30), t)
            .await
            .expect("stuck")
            .unwrap();
    }
}

#[tokio::test]
async fn the_guest_side_ends_when_dined_goes_away() {
    let (guest, host) = std::os::unix::net::UnixStream::pair().unwrap();
    let l = StdListener::bind("127.0.0.1:0").unwrap();
    let gr = guest.try_clone().unwrap();
    let t = std::thread::spawn(move || dine_guest::services::serve(vec![(ECHO, l)], gr, guest));
    drop(host);
    let start = std::time::Instant::now();
    while !t.is_finished() {
        assert!(start.elapsed() < Duration::from_secs(5), "still serving");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

// dined restarting: no pipe for a while. A connection made then is
// accepted and waits; the next pipe serves it.
#[tokio::test]
async fn a_connection_made_while_no_pipe_is_attached_waits_for_the_next() {
    let (k, at) = keeper(Duration::from_secs(30));
    let mut c = TcpStream::connect(&at).await.unwrap();
    let early = tokio::spawn(async move {
        echoes(&mut c, b"early").await;
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    let _pipe = attach(&k);
    tokio::time::timeout(Duration::from_secs(10), early)
        .await
        .expect("stuck")
        .unwrap();
}

#[tokio::test]
async fn the_ports_outlive_a_pipe_and_the_next_pipe_serves_them() {
    let (k, at) = keeper(Duration::from_secs(30));
    let first = attach(&k);
    echoes(&mut TcpStream::connect(&at).await.unwrap(), b"one").await;
    first.shutdown(std::net::Shutdown::Both).unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    // dined is gone: the port still takes connections.
    let mut c = TcpStream::connect(&at)
        .await
        .expect("the port closed with the pipe");
    let _second = attach(&k);
    echoes(&mut c, b"two").await;
}

#[tokio::test]
async fn a_connection_waits_for_a_pipe_only_so_long() {
    let (_k, at) = keeper(Duration::from_millis(300));
    let mut c = TcpStream::connect(&at).await.unwrap();
    let mut b = [0u8; 1];
    let n = tokio::time::timeout(Duration::from_secs(5), c.read(&mut b))
        .await
        .expect("still waiting")
        .unwrap_or(0);
    assert_eq!(n, 0);
}

// A dined stopping detaches: what it carries goes on to the end, and
// connections made from then on wait for the next dined.
#[tokio::test]
async fn a_detached_pipe_finishes_its_connections_and_takes_no_new_ones() {
    let (k, at) = keeper(Duration::from_secs(30));
    let (guest, host) = std::os::unix::net::UnixStream::pair().unwrap();
    {
        let k = k.clone();
        std::thread::spawn(move || {
            let r = guest.try_clone().unwrap();
            k.attach(r, guest)
        });
    }
    let (go, detach) = tokio::sync::oneshot::channel::<()>();
    let _old = dined_side_until(host, async move {
        let _ = detach.await;
    });
    let mut carried = TcpStream::connect(&at).await.unwrap();
    echoes(&mut carried, b"before").await;
    go.send(()).unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    let mut waiting = TcpStream::connect(&at).await.unwrap();
    let waited = tokio::spawn(async move {
        echoes(&mut waiting, b"next dined").await;
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        !waited.is_finished(),
        "the detached dined took a new connection"
    );
    echoes(&mut carried, b"still carried").await;
    let _new = attach(&k);
    tokio::time::timeout(Duration::from_secs(10), waited)
        .await
        .expect("stuck")
        .unwrap();
}
