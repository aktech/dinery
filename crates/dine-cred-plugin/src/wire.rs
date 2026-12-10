//! The packet layer of the socket between dined and a plug-in: one JSON
//! object per `SOCK_SEQPACKET` packet, at most [`MAX_MESSAGE`] bytes, with
//! at most one socket riding along as `SCM_RIGHTS`. The SDK uses it, and so
//! can a test that plays dined.

use dine_proto::cred_plugin::MAX_MESSAGE;
use rustix::io::Errno;
use rustix::net::{
    RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, ReturnFlags, SendAncillaryBuffer,
    SendAncillaryMessage, SendFlags, recvmsg, sendmsg,
};
use serde::{Serialize, de::DeserializeOwned};
use std::io::{self, IoSlice, IoSliceMut};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};

/// How many fds one receive makes room for. Past the first they are
/// closed; past this many the kernel drops them itself.
const FDS_ROOM: usize = 4;

/// Sends `msg` as one packet, with `fd` in it if given.
pub fn send<T: Serialize>(sock: impl AsFd, msg: &T, fd: Option<BorrowedFd<'_>>) -> io::Result<()> {
    let bytes = serde_json::to_vec(msg)?;
    if bytes.len() > MAX_MESSAGE {
        return Err(invalid(format!(
            "a message of {} bytes, over the {MAX_MESSAGE} a packet holds",
            bytes.len()
        )));
    }
    let fds: Vec<BorrowedFd<'_>> = fd.into_iter().collect();
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut control = SendAncillaryBuffer::new(&mut space);
    if !fds.is_empty() {
        control.push(SendAncillaryMessage::ScmRights(&fds));
    }
    let iov = [IoSlice::new(&bytes)];
    loop {
        match sendmsg(sock.as_fd(), &iov, &mut control, SendFlags::NOSIGNAL) {
            Err(Errno::INTR) => continue,
            Err(e) => return Err(e.into()),
            Ok(n) if n == bytes.len() => return Ok(()),
            Ok(_) => return Err(invalid("a packet went out cut short".into())),
        }
    }
}

/// Receives one packet: the message and the fd it carried, or `None` when
/// the other side closed the socket. A packet over [`MAX_MESSAGE`] bytes,
/// or one that is not a `T`, is an error. Of several fds in one packet only
/// the first is kept; the others are closed.
pub fn recv<T: DeserializeOwned>(sock: impl AsFd) -> io::Result<Option<(T, Option<OwnedFd>)>> {
    let mut buf = vec![0u8; MAX_MESSAGE];
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(FDS_ROOM))];
    let mut control = RecvAncillaryBuffer::new(&mut space);
    let got = loop {
        let mut iov = [IoSliceMut::new(&mut buf)];
        match recvmsg(
            sock.as_fd(),
            &mut iov,
            &mut control,
            RecvFlags::CMSG_CLOEXEC,
        ) {
            Err(Errno::INTR) => continue,
            r => break r?,
        }
    };
    // Taking the fds out first means every one of them is owned, so the
    // ones not kept are closed on every path below.
    let mut fds = control.drain().flat_map(|m| match m {
        RecvAncillaryMessage::ScmRights(fds) => fds.collect::<Vec<_>>(),
        _ => Vec::new(),
    });
    let fd = fds.next();
    drop(fds.collect::<Vec<_>>());
    if got.flags.contains(ReturnFlags::TRUNC) {
        return Err(invalid(format!(
            "a packet over the {MAX_MESSAGE} bytes a message may be"
        )));
    }
    if got.bytes == 0 {
        return Ok(None);
    }
    let msg = serde_json::from_slice(&buf[..got.bytes])
        // Only where: serde's text can quote a value, and a value can be a
        // secret.
        .map_err(|e| {
            invalid(format!(
                "a message that does not read ({:?} error at line {} column {})",
                e.classify(),
                e.line(),
                e.column()
            ))
        })?;
    Ok(Some((msg, fd)))
}

pub(crate) fn invalid(why: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}
