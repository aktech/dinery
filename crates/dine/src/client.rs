//! Talks to dined. One stream per request.

use crate::wire::{read_frame, write_frame};
use dine_proto::term::{TermDecoder, TermFrame};
use dine_proto::{AgentId, AgentStatus, AttachHello, Request, Response};
use std::path::Path;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::UnixStream;

pub trait Stream: AsyncRead + AsyncWrite + Unpin + Send + 'static {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send + 'static> Stream for T {}

pub struct Client {
    stream: Box<dyn Stream>,
}

impl Client {
    /// This machine's dined, or the machine `dine --on` aimed at.
    pub async fn connect(socket: &Path) -> anyhow::Result<Client> {
        if let Some(r) = crate::remote::get() {
            return Ok(Client {
                stream: r.stream().await?,
            });
        }
        let s = UnixStream::connect(socket).await.map_err(|e| {
            anyhow::anyhow!(
                "cannot reach dined at {}: {e}. Is it running? Start it with `dine daemon`.",
                socket.display()
            )
        })?;
        Ok(Client {
            stream: Box::new(s),
        })
    }

    pub fn from_stream(stream: impl Stream) -> Client {
        Client {
            stream: Box::new(stream),
        }
    }

    /// The stream itself, for one that `raw` switched to its own frames.
    pub fn into_stream(self) -> Box<dyn Stream> {
        self.stream
    }

    /// A request already in JSON form, such as one a device signed.
    pub async fn request_value(mut self, req: &serde_json::Value) -> anyhow::Result<Response> {
        write_frame(&mut self.stream, req).await?;
        read_frame(&mut self.stream).await
    }

    pub async fn request(mut self, req: &Request) -> anyhow::Result<Response> {
        write_frame(&mut self.stream, req).await?;
        read_frame(&mut self.stream).await
    }

    pub async fn attach(
        mut self,
        agent: &AgentId,
        interactive: bool,
        cols: u16,
        rows: u16,
    ) -> anyhow::Result<Attached> {
        match self
            .request_keep(&Request::Attach {
                agent: agent.clone(),
            })
            .await?
        {
            Response::Ok => {}
            Response::Error { message } => anyhow::bail!(message),
            other => anyhow::bail!("unexpected reply {other:?}"),
        }
        let mut a = Attached {
            stream: self.stream,
            dec: TermDecoder::default(),
            status: None,
            exit: None,
        };
        a.send(TermFrame::Hello(AttachHello {
            interactive,
            cols,
            rows,
            activity: false,
        }))
        .await?;
        Ok(a)
    }

    /// Sends a request that switches the stream to raw bytes (`Tunnel`).
    pub async fn raw(&mut self, req: &Request) -> anyhow::Result<&mut Box<dyn Stream>> {
        match self.request_keep(req).await? {
            Response::Ok => Ok(&mut self.stream),
            Response::Error { message } => anyhow::bail!(message),
            other => anyhow::bail!("unexpected reply {other:?}"),
        }
    }

    /// A request whose stream goes on after its reply (`WorkPackStream`):
    /// the reply, and the stream.
    pub async fn request_then(
        mut self,
        req: &Request,
    ) -> anyhow::Result<(Response, Box<dyn Stream>)> {
        let r = self.request_keep(req).await?;
        Ok((r, self.stream))
    }

    async fn request_keep(&mut self, req: &Request) -> anyhow::Result<Response> {
        write_frame(&mut self.stream, req).await?;
        read_frame(&mut self.stream).await
    }
}

pub type StreamReader = tokio::io::ReadHalf<Box<dyn Stream>>;
pub type StreamWriter = tokio::io::WriteHalf<Box<dyn Stream>>;

pub struct Attached {
    stream: Box<dyn Stream>,
    dec: TermDecoder,
    pub status: Option<AgentStatus>,
    pub exit: Option<i32>,
}

impl Attached {
    pub async fn next_frame(&mut self) -> anyhow::Result<Option<TermFrame>> {
        let mut buf = [0u8; 32 * 1024];
        loop {
            if let Some(f) = self.dec.next_frame()? {
                match &f {
                    TermFrame::Status(s) => self.status = Some(*s),
                    TermFrame::Exit(c) => self.exit = Some(*c),
                    _ => {}
                }
                return Ok(Some(f));
            }
            let n = self.stream.read(&mut buf).await?;
            if n == 0 {
                return Ok(None);
            }
            self.dec.push(&buf[..n]);
        }
    }

    /// Next terminal output, recording status and exit frames on the way.
    pub async fn next_output(&mut self) -> anyhow::Result<Option<Vec<u8>>> {
        loop {
            match self.next_frame().await? {
                None => return Ok(None),
                Some(TermFrame::Data(d)) => return Ok(Some(d)),
                Some(_) => {}
            }
        }
    }

    pub async fn send(&mut self, f: TermFrame) -> anyhow::Result<()> {
        self.stream.write_all(&f.encode()).await?;
        self.stream.flush().await?;
        Ok(())
    }

    pub async fn send_input(&mut self, bytes: &[u8]) -> anyhow::Result<()> {
        self.send(TermFrame::Data(bytes.to_vec())).await
    }

    pub fn split(self) -> (StreamReader, StreamWriter, TermDecoder) {
        let (r, w) = tokio::io::split(self.stream);
        (r, w, self.dec)
    }
}
