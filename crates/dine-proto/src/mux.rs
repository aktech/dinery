//! Connections carried over one pipe, for host services: dine-guest
//! accepts a connection on a loopback port in the sandbox and opens it on
//! the pipe; both ends then send its bytes and close their side.
//!
//! A frame is `[kind u8][conn u32][len u32][payload]`, big-endian. Open's
//! payload is the service's port (u16); Data's is bytes; Close has none and
//! means its sender will write no more on that connection. Detach (conn 0,
//! no payload) is dined stopping: it finishes what it carries and the
//! guest sends it no new connection.

use std::io::{self, Read};

/// The loopback port in the sandbox for each host service.
pub const KUBE_PORT: u16 = 7480;
pub const AWS_PORT: u16 = 7481;
pub const GCP_PORT: u16 = 7482;
pub const AZURE_PORT: u16 = 7483;
pub const DB_PORT: u16 = 7484;
/// dine's cookie proxy for the sandbox's first Chrome profile; the next
/// ones on the ports after it, up to the end of `SERVICE_PORTS`.
pub const COOKIE_PORT: u16 = 7485;
/// Every port a host service may hold: never offered as a preview.
pub const SERVICE_PORTS: std::ops::RangeInclusive<u16> = 7480..=7489;

/// The most bytes one Data frame carries.
pub const MAX_DATA: usize = 64 * 1024;
const HEAD: usize = 9;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    Open { conn: u32, port: u16 },
    Data { conn: u32, data: Vec<u8> },
    Close { conn: u32 },
    Detach,
}

pub fn encode(f: &Frame) -> Vec<u8> {
    let (kind, conn, payload): (u8, u32, &[u8]) = match f {
        Frame::Open { conn, port } => {
            let mut v = vec![1, 0, 0, 0, 0, 0, 0, 0, 2];
            v[1..5].copy_from_slice(&conn.to_be_bytes());
            v.extend(port.to_be_bytes());
            return v;
        }
        Frame::Data { conn, data } => (2, *conn, data),
        Frame::Close { conn } => (3, *conn, &[]),
        Frame::Detach => (4, 0, &[]),
    };
    let mut v = Vec::with_capacity(HEAD + payload.len());
    v.push(kind);
    v.extend(conn.to_be_bytes());
    v.extend((payload.len() as u32).to_be_bytes());
    v.extend(payload);
    v
}

fn parse(head: &[u8; HEAD], payload: Vec<u8>) -> Result<Frame, String> {
    let conn = u32::from_be_bytes(head[1..5].try_into().expect("4 bytes"));
    match head[0] {
        1 if payload.len() == 2 => Ok(Frame::Open {
            conn,
            port: u16::from_be_bytes([payload[0], payload[1]]),
        }),
        2 => Ok(Frame::Data {
            conn,
            data: payload,
        }),
        3 if payload.is_empty() => Ok(Frame::Close { conn }),
        4 if payload.is_empty() && conn == 0 => Ok(Frame::Detach),
        k => Err(format!("not a connection frame: kind {k}")),
    }
}

fn length(head: &[u8; HEAD]) -> Result<usize, String> {
    let len = u32::from_be_bytes(head[5..9].try_into().expect("4 bytes")) as usize;
    if len > MAX_DATA {
        return Err(format!("a frame of {len} bytes is too large"));
    }
    Ok(len)
}

/// Reads one frame; an error once the pipe ends or carries something else.
pub fn read(r: &mut impl Read) -> io::Result<Frame> {
    let mut head = [0u8; HEAD];
    r.read_exact(&mut head)?;
    let len = length(&head).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let mut payload = vec![0u8; len];
    r.read_exact(&mut payload)?;
    parse(&head, payload).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Frames out of bytes as they arrive.
#[derive(Default)]
pub struct Decoder {
    buf: Vec<u8>,
}

impl Decoder {
    pub fn push(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    /// The next whole frame, if one has arrived.
    pub fn next_frame(&mut self) -> Result<Option<Frame>, String> {
        let Some(head) = self.buf.get(..HEAD) else {
            return Ok(None);
        };
        let head: [u8; HEAD] = head.try_into().expect("HEAD bytes");
        let len = length(&head)?;
        if self.buf.len() < HEAD + len {
            return Ok(None);
        }
        let payload = self.buf[HEAD..HEAD + len].to_vec();
        self.buf.drain(..HEAD + len);
        parse(&head, payload).map(Some)
    }
}
