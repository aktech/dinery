//! One HTTP/1 connection of a host service (a sandbox's cluster, cloud or
//! identity endpoint). When dined stops (`stop`), each answer carries
//! `Connection: close`, so the client opens its next call on a new
//! connection, which waits in the sandbox for the next dined. Closing an
//! idle connection at once would race a client sending on it; one still
//! idle after `IDLE_GRACE` is closed.

use hyper::body::{Body, Incoming};
use hyper::service::Service;
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use std::sync::LazyLock;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::watch;

const IDLE_GRACE: std::time::Duration = std::time::Duration::from_secs(3);

static STOPPING: LazyLock<watch::Sender<bool>> = LazyLock::new(|| watch::channel(false).0);

/// dined is stopping: every connection closes after its request in progress.
pub fn stop() {
    STOPPING.send_replace(true);
}

/// Done once dined is stopping.
pub async fn stopping() {
    let _ = STOPPING.subscribe().wait_for(|s| *s).await;
}

fn is_stopping() -> bool {
    *STOPPING.borrow()
}

/// Serves `io` with `svc` until the client is done or dined stops.
/// `upgrades` lets a request take the connection over (a cluster's exec).
pub async fn serve<IO, S, B>(io: IO, svc: S, upgrades: bool)
where
    IO: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    S: Service<Request<Incoming>, Response = Response<B>> + Send,
    S::Future: Send + 'static,
    S::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
    B: Body + Send + 'static,
    B::Data: Send,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    let svc = std::sync::Arc::new(svc);
    let svc = hyper::service::service_fn(move |req| {
        let answer = svc.call(req);
        async move {
            let mut r = answer.await?;
            if is_stopping() {
                r.headers_mut().insert(
                    hyper::header::CONNECTION,
                    hyper::header::HeaderValue::from_static("close"),
                );
            }
            Ok::<_, S::Error>(r)
        }
    });
    let b = hyper::server::conn::http1::Builder::new();
    if upgrades {
        let c = b.serve_connection(TokioIo::new(io), svc).with_upgrades();
        tokio::pin!(c);
        tokio::select! {
            _ = c.as_mut() => {}
            _ = async { stopping().await; tokio::time::sleep(IDLE_GRACE).await } => {
                c.as_mut().graceful_shutdown();
                let _ = c.await;
            }
        }
    } else {
        let c = b.serve_connection(TokioIo::new(io), svc);
        tokio::pin!(c);
        tokio::select! {
            _ = c.as_mut() => {}
            _ = async { stopping().await; tokio::time::sleep(IDLE_GRACE).await } => {
                c.as_mut().graceful_shutdown();
                let _ = c.await;
            }
        }
    }
}
