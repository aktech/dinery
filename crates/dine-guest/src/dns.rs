//! `dine-guest dns`: the sandbox's resolver while its traffic is logged.
//! It takes DNS questions on 127.0.0.53:53 (UDP and TCP) and asks each
//! over TCP at `dine_proto::netaudit::DNS_RELAY`, which msb carries to the
//! host's egress proxy; the answer comes back unchanged. The sandbox's
//! own resolver at the gateway is refused, so no question leaves another
//! way.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::time::Duration;

/// Where questions are taken.
pub const LISTEN: (Ipv4Addr, u16) = (Ipv4Addr::new(127, 0, 0, 53), 53);

const ASK: Duration = Duration::from_secs(5);

fn relay() -> SocketAddr {
    let (ip, port) = dine_proto::netaudit::DNS_RELAY;
    SocketAddr::from((ip, port))
}

/// Asks `query` at `to` over TCP: the answer.
pub fn ask(to: SocketAddr, query: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut s = TcpStream::connect_timeout(&to, ASK)?;
    s.set_read_timeout(Some(ASK))?;
    s.set_write_timeout(Some(ASK))?;
    let mut out = (query.len() as u16).to_be_bytes().to_vec();
    out.extend_from_slice(query);
    s.write_all(&out)?;
    let mut len = [0u8; 2];
    s.read_exact(&mut len)?;
    let mut a = vec![0u8; u16::from_be_bytes(len) as usize];
    s.read_exact(&mut a)?;
    Ok(a)
}

/// Serves until killed. Another one already serving is no error.
pub fn serve() -> std::io::Result<()> {
    let udp = match UdpSocket::bind(LISTEN) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => return Ok(()),
        Err(e) => return Err(e),
    };
    let tcp = TcpListener::bind(LISTEN)?;
    serve_on(udp, tcp, relay())
}

/// Serves questions from `udp` and `tcp`, asking `to`.
pub fn serve_on(udp: UdpSocket, tcp: TcpListener, to: SocketAddr) -> std::io::Result<()> {
    std::thread::spawn(move || {
        for s in tcp.incoming().flatten() {
            std::thread::spawn(move || serve_tcp(s, to));
        }
    });
    let mut buf = vec![0u8; 65_535];
    loop {
        let (n, from) = udp.recv_from(&mut buf)?;
        let q = buf[..n].to_vec();
        let sock = udp.try_clone()?;
        std::thread::spawn(move || {
            if let Ok(a) = ask(to, &q) {
                let _ = sock.send_to(&a, from);
            }
        });
    }
}

fn serve_tcp(mut s: TcpStream, to: SocketAddr) {
    let _ = s.set_read_timeout(Some(Duration::from_secs(30)));
    loop {
        let mut len = [0u8; 2];
        if s.read_exact(&mut len).is_err() {
            return;
        }
        let mut q = vec![0u8; u16::from_be_bytes(len) as usize];
        if s.read_exact(&mut q).is_err() {
            return;
        }
        let Ok(a) = ask(to, &q) else { return };
        let mut out = (a.len() as u16).to_be_bytes().to_vec();
        out.extend_from_slice(&a);
        if s.write_all(&out).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A TCP DNS server that answers each question with itself, id kept.
    fn upstream() -> SocketAddr {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = l.local_addr().unwrap();
        std::thread::spawn(move || {
            for mut s in l.incoming().flatten() {
                std::thread::spawn(move || {
                    let mut len = [0u8; 2];
                    while s.read_exact(&mut len).is_ok() {
                        let mut q = vec![0u8; u16::from_be_bytes(len) as usize];
                        s.read_exact(&mut q).unwrap();
                        q.extend_from_slice(b"-answered");
                        let mut out = (q.len() as u16).to_be_bytes().to_vec();
                        out.extend_from_slice(&q);
                        s.write_all(&out).unwrap();
                    }
                });
            }
        });
        at
    }

    #[test]
    fn udp_and_tcp_questions_are_asked_over_tcp_and_answered() {
        let to = upstream();
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        let tcp = TcpListener::bind("127.0.0.1:0").unwrap();
        let (u_at, t_at) = (udp.local_addr().unwrap(), tcp.local_addr().unwrap());
        std::thread::spawn(move || serve_on(udp, tcp, to));
        let c = UdpSocket::bind("127.0.0.1:0").unwrap();
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        c.send_to(b"\x00\x07question", u_at).unwrap();
        let mut b = [0u8; 512];
        let n = c.recv(&mut b).unwrap();
        assert_eq!(&b[..n], b"\x00\x07question-answered");
        assert_eq!(ask(t_at, b"\x00\x08q2").unwrap(), b"\x00\x08q2-answered");
    }
}
