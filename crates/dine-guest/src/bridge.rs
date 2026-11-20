//! Byte pipes between this process's stdio and a socket.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::os::unix::net::UnixStream;

pub trait Duplex: Read + Write + Send + 'static {
    fn try_clone_box(&self) -> io::Result<Box<dyn Duplex>>;
    fn shutdown_write(&self);
}

impl Duplex for UnixStream {
    fn try_clone_box(&self) -> io::Result<Box<dyn Duplex>> {
        Ok(Box::new(self.try_clone()?))
    }
    fn shutdown_write(&self) {
        let _ = self.shutdown(Shutdown::Write);
    }
}

impl Duplex for TcpStream {
    fn try_clone_box(&self) -> io::Result<Box<dyn Duplex>> {
        Ok(Box::new(self.try_clone()?))
    }
    fn shutdown_write(&self) {
        let _ = self.shutdown(Shutdown::Write);
    }
}

/// What reaching the end of stdin does to the socket.
#[derive(Clone, Copy)]
pub enum OnEof {
    /// Half-close the socket, so the other side sees the end of input.
    Shutdown,
    /// Leave it open. Some TCP servers hang up on a half-closed socket
    /// before they answer, so tunnels keep it open until the server closes.
    KeepOpen,
}

/// Copies stdin to the socket and the socket to stdout until the socket closes.
pub fn stdio(sock: impl Duplex, on_eof: OnEof) -> io::Result<()> {
    let mut reader = sock.try_clone_box()?;
    let writer = sock;
    let up = std::thread::spawn(move || {
        let mut writer = writer;
        let _ = io::copy(&mut io::stdin().lock(), &mut writer);
        if let OnEof::Shutdown = on_eof {
            writer.shutdown_write();
        }
    });
    let mut out = io::stdout().lock();
    let mut buf = [0u8; 32 * 1024];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])?;
        out.flush()?;
    }
    drop(up);
    Ok(())
}
