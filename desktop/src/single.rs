//! One running app per user. A second launch (a menu entry clicked again)
//! wakes the first over a Unix socket in the user's runtime directory, so it
//! comes to the front, and exits.

use std::io;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;

pub enum Claim {
    /// This is the first instance; later launches arrive on the listener.
    First(UnixListener),
    /// Another instance is running and has been woken.
    Forwarded,
}

pub fn claim(socket: &Path) -> io::Result<Claim> {
    match UnixStream::connect(socket) {
        Ok(_) => return Ok(Claim::Forwarded),
        // Nobody listens: an instance that crashed left its socket behind.
        Err(e) if e.kind() == io::ErrorKind::ConnectionRefused => std::fs::remove_file(socket)?,
        Err(_) => {}
    }
    Ok(Claim::First(UnixListener::bind(socket)?))
}

/// Waits for the next later launch.
pub fn receive(listener: &UnixListener) -> io::Result<()> {
    listener.accept().map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!(
            "dine-desktop-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_second_launch_wakes_the_first() {
        let sock = dir().join("a.sock");
        let Claim::First(listener) = claim(&sock).unwrap() else {
            panic!("the first launch must own the socket");
        };
        let second = std::thread::spawn({
            let sock = sock.clone();
            move || matches!(claim(&sock).unwrap(), Claim::Forwarded)
        });
        receive(&listener).unwrap();
        assert!(second.join().unwrap());
    }

    #[test]
    fn a_socket_left_by_a_crashed_app_does_not_block_the_next_launch() {
        let sock = dir().join("b.sock");
        drop(UnixListener::bind(&sock).unwrap());
        assert!(sock.exists());
        assert!(matches!(claim(&sock).unwrap(), Claim::First(_)));
    }
}
