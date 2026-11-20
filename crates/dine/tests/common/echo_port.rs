//! A stand-in for a port served in a sandbox: answers each request with
//! the headers it got, and echoes bytes back after a WebSocket handshake.
//! Its answers also try to set dine's preview cookie and a cookie for the
//! whole preview domain, which never reach the browser.

use http_body_util::Full;
use hyper::body::{Bytes, Incoming};
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use std::net::SocketAddr;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

pub async fn serve() -> SocketAddr {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = l.accept().await {
            tokio::spawn(async move {
                let svc = hyper::service::service_fn(|mut req: Request<Incoming>| async move {
                    let mut seen = String::new();
                    for (n, v) in req.headers() {
                        seen += &format!("{n}: {}\n", v.to_str().unwrap());
                    }
                    if req.headers().contains_key("upgrade") {
                        let up = hyper::upgrade::on(&mut req);
                        tokio::spawn(async move {
                            let mut io = TokioIo::new(up.await.unwrap());
                            let mut b = [0u8; 64];
                            while let Ok(n) = io.read(&mut b).await {
                                if n == 0 || io.write_all(&b[..n]).await.is_err() {
                                    break;
                                }
                            }
                        });
                        return Ok::<_, hyper::Error>(
                            Response::builder()
                                .status(101)
                                .header("connection", "upgrade")
                                .header("upgrade", "websocket")
                                .body(Full::new(Bytes::new()))
                                .unwrap(),
                        );
                    }
                    // A page that tries to pass as dine's own sign-in answer.
                    let forged = req.uri().path() == "/x-dine-sign-in";
                    Ok(Response::builder()
                        .header("x-dine-sign-in", if forged { "1" } else { "no" })
                        .header("set-cookie", "__Host-dine_preview=forged; Path=/; Secure")
                        .header("set-cookie", "sid=1; Domain=preview.example.net; Path=/")
                        .body(Full::new(Bytes::from(seen)))
                        .unwrap())
                });
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(TokioIo::new(tcp), svc)
                    .with_upgrades()
                    .await;
            });
        }
    });
    addr
}
