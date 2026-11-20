//! `dine-guest connect` must not pass the client's end-of-input on to the
//! server: some servers close on a half-closed socket before they answer.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::{Command, Stdio};
use std::time::Duration;

#[test]
fn a_server_that_hangs_up_on_half_close_still_answers() {
    if !loopback_works() {
        eprintln!(
            "skipped: this host intercepts loopback TCP; scripts/guest-tests.sh runs it in a sandbox"
        );
        return;
    }
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        let mut req = [0u8; 1024];
        let n = s.read(&mut req).unwrap();
        assert!(n > 0);
        // Like Chrome's DevTools server: if the client already sent FIN, drop it.
        s.set_read_timeout(Some(Duration::from_millis(300)))
            .unwrap();
        let mut probe = [0u8; 1];
        if let Ok(0) = s.read(&mut probe) {
            return;
        }
        s.write_all(b"HTTP/1.0 200 OK\r\n\r\nanswered").unwrap();
    });
    let mut child = Command::new(env!("CARGO_BIN_EXE_dine-guest"))
        .args(["connect", &port.to_string()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"GET / HTTP/1.0\r\n\r\n")
        .unwrap();
    let mut out = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut out)
        .unwrap();
    child.wait().unwrap();
    assert!(out.ends_with("answered"), "{out:?}");
}

fn loopback_works() -> bool {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    l.set_nonblocking(true).unwrap();
    let _c = std::net::TcpStream::connect(addr);
    for _ in 0..50 {
        if l.accept().is_ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}
