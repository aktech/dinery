//! `dine open`: a local port that forwards to a port inside a sandbox, so a
//! desktop browser opens the preview on its own origin with WebSockets and
//! cookies intact.

use crate::client::Client;
use dine_proto::{Request, WorkspaceId};
use std::path::Path;
use tokio::net::TcpListener;

pub async fn forward(
    socket: &Path,
    workspace: WorkspaceId,
    port: u16,
    browser: bool,
) -> anyhow::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let url = format!("http://127.0.0.1:{}/", listener.local_addr()?.port());
    println!("{workspace}:{port} is at {url}  (Ctrl-C stops it)");
    if browser {
        for opener in ["xdg-open", "open"] {
            if std::process::Command::new(opener).arg(&url).spawn().is_ok() {
                break;
            }
        }
    }
    loop {
        let (mut tcp, _) = listener.accept().await?;
        let socket = socket.to_owned();
        let workspace = workspace.clone();
        tokio::spawn(async move {
            let mut c = Client::connect(&socket).await?;
            let stream = c.raw(&Request::Tunnel { workspace, port }).await?;
            tokio::io::copy_bidirectional(&mut tcp, stream).await?;
            anyhow::Ok(())
        });
    }
}
