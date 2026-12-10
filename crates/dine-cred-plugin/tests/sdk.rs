//! The SDK against a fake dined: a SEQPACKET socket pair in this process,
//! the test playing dined on one end.

use dine_cred_plugin::{Plugin, Session, placeholder_ok, wire};
use dine_proto::cred_plugin::{CAP_DIAL, FromPlugin, MAX_MESSAGE, ToPlugin};
use rustix::net::{
    AddressFamily, SendAncillaryBuffer, SendAncillaryMessage, SocketFlags, SocketType, socketpair,
};
use std::collections::BTreeMap;
use std::io::{IoSlice, Read, Write};
use std::mem::MaybeUninit;
use std::net::{TcpListener, TcpStream};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;

fn seqpacket() -> (OwnedFd, OwnedFd) {
    socketpair(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )
    .unwrap()
}

fn hello(versions: Vec<u32>) -> ToPlugin {
    ToPlugin::Hello {
        versions,
        capabilities: vec![CAP_DIAL.into()],
    }
}

fn start() -> ToPlugin {
    ToPlugin::Start {
        credential: "cache".into(),
        sandbox: "dine-test".into(),
        placeholder: "dine-plugin-abc".into(),
        fields: BTreeMap::from([("host".into(), "127.0.0.1".into())]),
        secrets: BTreeMap::from([("password".into(), "real-secret".into())]),
    }
}

fn recv(dined: &OwnedFd) -> FromPlugin {
    let (msg, fd) = wire::recv::<FromPlugin>(dined).unwrap().expect("a message");
    assert!(fd.is_none(), "the plug-in never sends a socket");
    msg
}

#[test]
fn the_handshake_answers_hello_and_reads_start() {
    let (dined, plugin) = seqpacket();
    wire::send(&dined, &hello(vec![1]), None).unwrap();
    wire::send(&dined, &start(), None).unwrap();
    let (_plugin, start) = Plugin::from_fd(plugin).unwrap();
    assert_eq!(
        recv(&dined),
        FromPlugin::Hello {
            version: 1,
            capabilities: vec![CAP_DIAL.into()]
        }
    );
    assert_eq!(start.credential, "cache");
    assert_eq!(start.placeholder, "dine-plugin-abc");
    assert_eq!(start.fields["host"], "127.0.0.1");
    assert_eq!(start.secrets["password"], "real-secret");
    assert!(!format!("{start:?}").contains("real-secret"));
}

#[test]
fn a_dined_without_version_1_is_refused() {
    let (dined, plugin) = seqpacket();
    wire::send(&dined, &hello(vec![2]), None).unwrap();
    let e = Plugin::from_fd(plugin).err().expect("refused");
    assert!(e.to_string().contains("version"), "{e}");
    assert!(matches!(recv(&dined), FromPlugin::Fatal { .. }));
}

/// A plug-in past its handshake, serving with `handler` on a thread.
fn serving(
    handler: impl Fn(Session) + Send + Sync + 'static,
) -> (OwnedFd, std::thread::JoinHandle<std::io::Result<()>>) {
    let (dined, plugin) = seqpacket();
    wire::send(&dined, &hello(vec![1]), None).unwrap();
    wire::send(&dined, &start(), None).unwrap();
    let (plugin, _) = Plugin::from_fd(plugin).unwrap();
    assert!(matches!(recv(&dined), FromPlugin::Hello { .. }));
    let serve = std::thread::spawn(move || plugin.serve(handler));
    assert_eq!(recv(&dined), FromPlugin::Ready);
    (dined, serve)
}

/// Hands the plug-in a client connection; returns the client's end.
fn connect_client(dined: &OwnedFd, conn: u64) -> UnixStream {
    let (client, theirs) = UnixStream::pair().unwrap();
    wire::send(dined, &ToPlugin::Conn { conn }, Some(theirs.as_fd())).unwrap();
    client
}

fn shutdown(dined: &OwnedFd) {
    let msg = ToPlugin::Shutdown {
        reason: "test over".into(),
    };
    wire::send(dined, &msg, None).unwrap();
}

#[test]
fn each_connection_reaches_the_handler_with_its_number() {
    let (dined, serve) = serving(|mut s| {
        let line = format!("conn {}", s.conn);
        s.client.write_all(line.as_bytes()).unwrap();
        s.end("said hello");
    });
    for conn in [7, 8] {
        let mut client = connect_client(&dined, conn);
        let mut got = String::new();
        client.read_to_string(&mut got).unwrap();
        assert_eq!(got, format!("conn {conn}"));
        assert_eq!(
            recv(&dined),
            FromPlugin::End {
                conn,
                reason: "said hello".into()
            }
        );
    }
    shutdown(&dined);
    serve.join().unwrap().unwrap();
}

#[test]
fn a_session_dropped_without_end_still_ends() {
    let (dined, serve) = serving(|_s| {});
    let _client = connect_client(&dined, 3);
    assert!(matches!(recv(&dined), FromPlugin::End { conn: 3, .. }));
    shutdown(&dined);
    serve.join().unwrap().unwrap();
}

#[test]
fn a_dial_returns_the_socket_dined_connected() {
    let (dined, serve) = serving(|s| {
        let mut up = s.dial("cache.example.com", 6379).unwrap();
        up.write_all(b"through").unwrap();
        s.end("dialed");
    });
    let upstream = TcpListener::bind("127.0.0.1:0").unwrap();
    let _client = connect_client(&dined, 1);
    let FromPlugin::Dial {
        dial,
        conn,
        host,
        port,
    } = recv(&dined)
    else {
        panic!("a dial");
    };
    assert_eq!((conn, host.as_str(), port), (1, "cache.example.com", 6379));
    let sock = TcpStream::connect(upstream.local_addr().unwrap()).unwrap();
    let msg = ToPlugin::Dialed { dial, error: None };
    wire::send(&dined, &msg, Some(sock.as_fd())).unwrap();
    drop(sock);
    let (mut accepted, _) = upstream.accept().unwrap();
    let mut got = String::new();
    accepted.read_to_string(&mut got).unwrap();
    assert_eq!(got, "through");
    assert!(matches!(recv(&dined), FromPlugin::End { conn: 1, .. }));
    shutdown(&dined);
    serve.join().unwrap().unwrap();
}

#[test]
fn a_refused_dial_is_an_error_saying_why() {
    let (dined, serve) = serving(|s| match s.dial("evil.example.com", 1) {
        Ok(_) => s.end("dialed"),
        Err(e) => s.end(&e.to_string()),
    });
    let _client = connect_client(&dined, 2);
    let FromPlugin::Dial { dial, .. } = recv(&dined) else {
        panic!("a dial");
    };
    let msg = ToPlugin::Dialed {
        dial,
        error: Some("not one of the plug-in's upstreams".into()),
    };
    wire::send(&dined, &msg, None).unwrap();
    let FromPlugin::End { conn: 2, reason } = recv(&dined) else {
        panic!("an end");
    };
    assert!(
        reason.contains("not one of the plug-in's upstreams"),
        "{reason}"
    );
    shutdown(&dined);
    serve.join().unwrap().unwrap();
}

#[test]
fn dined_closing_the_socket_ends_serve() {
    let (dined, serve) = serving(|_| {});
    drop(dined);
    serve.join().unwrap().unwrap();
}

#[test]
fn a_connection_without_a_socket_is_a_protocol_error() {
    let (dined, serve) = serving(|_| {});
    wire::send(&dined, &ToPlugin::Conn { conn: 1 }, None).unwrap();
    assert!(serve.join().unwrap().is_err());
}

#[test]
fn a_socket_on_a_message_that_carries_none_is_a_protocol_error() {
    let (dined, serve) = serving(|_| {});
    let (_a, b) = UnixStream::pair().unwrap();
    let msg = ToPlugin::Shutdown { reason: "x".into() };
    wire::send(&dined, &msg, Some(b.as_fd())).unwrap();
    assert!(serve.join().unwrap().is_err());
}

#[test]
fn a_packet_over_the_limit_is_a_protocol_error() {
    let (dined, serve) = serving(|_| {});
    let big = vec![b' '; MAX_MESSAGE + 1];
    rustix::net::send(&dined, &big, rustix::net::SendFlags::empty()).unwrap();
    assert!(serve.join().unwrap().is_err());
}

#[test]
fn of_two_sockets_in_one_packet_the_second_is_closed() {
    let (dined, serve) = serving(|mut s| {
        s.client.write_all(b"first").unwrap();
    });
    let (mut first, first_theirs) = UnixStream::pair().unwrap();
    let (mut second, second_theirs) = UnixStream::pair().unwrap();
    let bytes = serde_json::to_vec(&ToPlugin::Conn { conn: 1 }).unwrap();
    let fds = [first_theirs.as_fd(), second_theirs.as_fd()];
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(2))];
    let mut control = SendAncillaryBuffer::new(&mut space);
    assert!(control.push(SendAncillaryMessage::ScmRights(&fds)));
    rustix::net::sendmsg(
        &dined,
        &[IoSlice::new(&bytes)],
        &mut control,
        rustix::net::SendFlags::empty(),
    )
    .unwrap();
    drop((first_theirs, second_theirs));
    let mut got = String::new();
    first.read_to_string(&mut got).unwrap();
    assert_eq!(got, "first");
    // The plug-in holds no copy of the second: its peer sees the close.
    let mut rest = Vec::new();
    assert_eq!(second.read_to_end(&mut rest).unwrap(), 0);
    assert!(matches!(recv(&dined), FromPlugin::End { conn: 1, .. }));
    shutdown(&dined);
    serve.join().unwrap().unwrap();
}

#[test]
fn the_placeholder_check_takes_only_the_exact_value() {
    assert!(placeholder_ok(b"dine-plugin-abc", "dine-plugin-abc"));
    assert!(!placeholder_ok(b"dine-plugin-abd", "dine-plugin-abc"));
    assert!(!placeholder_ok(b"dine-plugin-ab", "dine-plugin-abc"));
    assert!(!placeholder_ok(b"dine-plugin-abcd", "dine-plugin-abc"));
    assert!(!placeholder_ok(b"", "dine-plugin-abc"));
    assert!(
        !placeholder_ok(b"", ""),
        "an empty placeholder opens nothing"
    );
}
