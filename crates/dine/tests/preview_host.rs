//! The preview server behind the HTTPS proxy, against a stand-in for a
//! sandbox port on this machine or on another machine of the fleet: who
//! gets through, and what the sandbox and the browser each see.

use crate::common;
use common::echo_port;
use dine::lan::Issuer;
use dine::preview_host::{self, Backend, COOKIE, Gate, OPEN_PATH, Place, Server, Target};
use dine_proto::WorkspaceId;
use http_body_util::{BodyExt, Empty};
use hyper::body::Bytes;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const DOMAIN: &str = "preview.example.net";
const HOST: &str = "3000-k3x9ab2q.preview.example.net";

fn target(port: u16) -> Target {
    Target {
        workspace: "k3x9ab2q".parse().unwrap(),
        port,
    }
}

/// Hands a stream to the other machine's preview server.
type Connect = Arc<dyn Fn(tokio::io::DuplexStream) + Send + Sync>;

/// A machine: its sandbox `k3x9ab2q` runs here when `addr` is set, else on
/// the machine `other` serves.
#[derive(Default)]
struct Fake {
    addr: Mutex<Option<SocketAddr>>,
    other: Mutex<Option<Connect>>,
    connects: AtomicUsize,
    relays: AtomicUsize,
    opened: Mutex<Vec<(Target, Option<Issuer>)>>,
}

impl Backend for Fake {
    type Io = TcpStream;
    type Relay = tokio::io::DuplexStream;
    fn place(&self, w: &WorkspaceId) -> Place {
        match (w.as_str(), self.addr.lock().unwrap().is_some()) {
            ("k3x9ab2q", true) => Place::Here,
            ("k3x9ab2q", false) => Place::Elsewhere("machine-a".into()),
            _ => Place::Unknown,
        }
    }
    async fn relay(&self, machine: &str) -> Result<Self::Relay, String> {
        assert_eq!(machine, "machine-a");
        self.relays.fetch_add(1, Ordering::SeqCst);
        let other = self.other.lock().unwrap().clone().unwrap();
        let (here, there) = tokio::io::duplex(64 * 1024);
        other(there);
        Ok(here)
    }
    async fn connect(&self, t: &Target) -> Result<TcpStream, String> {
        assert_eq!(t.port, 3000, "only port 3000 exists in this test");
        self.connects.fetch_add(1, Ordering::SeqCst);
        let addr = self.addr.lock().unwrap().unwrap();
        TcpStream::connect(addr).await.map_err(|e| e.to_string())
    }
    fn opened(&self, t: &Target, by: Option<&Issuer>) {
        self.opened.lock().unwrap().push((t.clone(), by.cloned()));
    }
}

struct Setup {
    server: SocketAddr,
    gate: Arc<Gate>,
    fake: Arc<Fake>,
}

const APP: &str = "https://dine.example.com";

async fn setup() -> Setup {
    setup_with(Some(APP)).await
}

async fn setup_with(app: Option<&str>) -> Setup {
    let fake = Arc::new(Fake::default());
    *fake.addr.lock().unwrap() = Some(echo_port::serve().await);
    let gate = Arc::new(Gate::default());
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let server = l.local_addr().unwrap();
    let s = Server::new(
        DOMAIN.into(),
        app.map(Into::into),
        gate.clone(),
        fake.clone(),
    );
    tokio::spawn(s.listen(l, Vec::new()));
    Setup { server, gate, fake }
}

/// The proxy reaches a machine whose sandbox runs on "machine-a": `gate` and
/// `fake` are machine-a's, `workstation` the machine the proxy reaches.
async fn setup_two() -> (Setup, Arc<Fake>) {
    setup_two_with(None, Some(APP)).await
}

/// `app_a` and `app_here`: the web app each machine knows, if any.
async fn setup_two_with(app_a: Option<&str>, app_here: Option<&str>) -> (Setup, Arc<Fake>) {
    let fake = Arc::new(Fake::default());
    *fake.addr.lock().unwrap() = Some(echo_port::serve().await);
    let gate = Arc::new(Gate::default());
    let on_machine_a = Server::new(
        DOMAIN.into(),
        app_a.map(Into::into),
        gate.clone(),
        fake.clone(),
    );
    let workstation = Arc::new(Fake::default());
    let connect: Connect = Arc::new(move |io| {
        tokio::spawn(on_machine_a.clone().connection(io));
    });
    *workstation.other.lock().unwrap() = Some(connect);
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let server = l.local_addr().unwrap();
    let s = Server::new(
        DOMAIN.into(),
        app_here.map(Into::into),
        Arc::new(Gate::default()),
        workstation.clone(),
    );
    tokio::spawn(s.listen(l, Vec::new()));
    (Setup { server, gate, fake }, workstation)
}

/// One connection to the preview server, as the proxy in front keeps.
struct Conn(hyper::client::conn::http1::SendRequest<Empty<Bytes>>);

impl Conn {
    async fn new(s: &Setup) -> Conn {
        let tcp = TcpStream::connect(s.server).await.unwrap();
        let (send, conn) = hyper::client::conn::http1::handshake(TokioIo::new(tcp))
            .await
            .unwrap();
        tokio::spawn(conn);
        Conn(send)
    }

    async fn get(
        &mut self,
        host: &str,
        path: &str,
        cookie: Option<&str>,
    ) -> (Response<()>, String) {
        let mut h = vec![];
        if let Some(c) = cookie {
            h.push(("cookie", c));
        }
        self.get_with(host, path, &h).await
    }

    async fn get_with(
        &mut self,
        host: &str,
        path: &str,
        headers: &[(&str, &str)],
    ) -> (Response<()>, String) {
        let mut b = Request::get(path).header("host", host);
        for (n, v) in headers {
            b = b.header(*n, *v);
        }
        let r = self
            .0
            .send_request(b.body(Empty::new()).unwrap())
            .await
            .unwrap();
        let (parts, body) = r.into_parts();
        let body = body.collect().await.unwrap().to_bytes();
        (
            Response::from_parts(parts, ()),
            String::from_utf8_lossy(&body).into(),
        )
    }
}

/// Opens a fresh link on `host` and returns the session cookie it set.
async fn sign_in(s: &Setup, c: &mut Conn, t: Target, host: &str) -> String {
    let by = Some(Issuer::Person("alice@example.com".into()));
    let token = s.gate.issue(t, by).unwrap();
    let (r, _) = c.get(host, &format!("{OPEN_PATH}?t={token}"), None).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    let set = r.headers()["set-cookie"].to_str().unwrap().to_owned();
    set.split(';').next().unwrap().to_owned()
}

#[tokio::test]
async fn without_a_session_nothing_reaches_the_sandbox() {
    let s = setup().await;
    let mut c = Conn::new(&s).await;
    let (r, body) = c.get(HOST, "/", None).await;
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    assert!(body.contains("Open this preview from dine"), "{body}");
    let (r, _) = c.get(HOST, "/", Some(&format!("{COOKIE}=0123"))).await;
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    let (r, _) = c.get("dine.example.com", "/", None).await;
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
    assert_eq!(s.fake.connects.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_link_sets_a_cookie_for_this_host_alone_and_works_once() {
    let s = setup().await;
    let mut c = Conn::new(&s).await;
    let token = s
        .gate
        .issue(
            target(3000),
            Some(Issuer::Person("alice@example.com".into())),
        )
        .unwrap();
    let link = format!("{OPEN_PATH}?t={token}");
    let (r, _) = c.get(HOST, &link, None).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    assert_eq!(r.headers()["location"], "/");
    assert_eq!(r.headers()["cache-control"], "no-store");
    let set = r.headers()["set-cookie"].to_str().unwrap();
    assert!(set.starts_with(&format!("{COOKIE}=")), "{set}");
    for attr in ["Path=/", "Secure", "HttpOnly", "SameSite=Lax"] {
        assert!(set.split("; ").any(|a| a == attr), "{attr} missing: {set}");
    }
    assert!(!set.to_ascii_lowercase().contains("domain"), "{set}");
    assert_eq!(
        *s.fake.opened.lock().unwrap(),
        [(
            target(3000),
            Some(Issuer::Person("alice@example.com".into()))
        )]
    );

    let (r, body) = c.get(HOST, &link, None).await;
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    assert!(body.contains("expired or was already used"), "{body}");
}

#[tokio::test]
async fn every_request_on_a_connection_needs_the_cookie_and_the_sandbox_never_sees_it() {
    let s = setup().await;
    let mut c = Conn::new(&s).await;
    let session = sign_in(&s, &mut c, target(3000), HOST).await;

    let (r, seen) = c
        .get(HOST, "/app.js", Some(&format!("theme=dark; {session}")))
        .await;
    assert_eq!(r.status(), StatusCode::OK, "{seen}");
    assert!(seen.contains("host: localhost:3000\n"), "{seen}");
    assert!(seen.contains("cookie: theme=dark\n"), "{seen}");
    assert!(!seen.contains("dine_preview"), "{seen}");
    // The sandbox may not replace dine's cookie nor set one for every preview.
    let set: Vec<_> = r.headers().get_all("set-cookie").iter().collect();
    assert_eq!(set, ["sid=1; Path=/"]);

    // The proxy in front sends other browsers' requests on the same connection.
    let (r, _) = c.get(HOST, "/", None).await;
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    let (r, _) = c.get(HOST, "/", Some(&session)).await;
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(
        s.fake.connects.load(Ordering::SeqCst),
        1,
        "one sandbox connection is reused"
    );
}

#[tokio::test]
async fn a_session_opens_only_its_own_port() {
    let s = setup().await;
    let mut c = Conn::new(&s).await;
    let session = sign_in(&s, &mut c, target(3000), HOST).await;
    let other = "3001-k3x9ab2q.preview.example.net";
    let (r, _) = c.get(other, "/", Some(&session)).await;
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);

    // A link for one port, opened on another, is spent and refused.
    let token = s.gate.issue(target(3000), None).unwrap();
    let (r, _) = c.get(other, &format!("{OPEN_PATH}?t={token}"), None).await;
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    let (r, _) = c.get(HOST, &format!("{OPEN_PATH}?t={token}"), None).await;
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_websocket_passes_bytes_both_ways_once_let_in() {
    let s = setup().await;
    let mut c = Conn::new(&s).await;
    let session = sign_in(&s, &mut c, target(3000), HOST).await;
    let handshake = |cookie: &str| {
        format!(
            "GET /hmr HTTP/1.1\r\nhost: {HOST}\r\norigin: https://{HOST}\r\ncookie: {cookie}\r\nconnection: upgrade\r\nupgrade: websocket\r\nsec-websocket-version: 13\r\nsec-websocket-key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
        )
    };

    let mut tcp = TcpStream::connect(s.server).await.unwrap();
    tcp.write_all(handshake("theme=dark").as_bytes())
        .await
        .unwrap();
    let mut head = vec![0u8; 1024];
    let n = tcp.read(&mut head).await.unwrap();
    assert!(
        head[..n].starts_with(b"HTTP/1.1 401"),
        "{}",
        String::from_utf8_lossy(&head[..n])
    );

    let mut tcp = TcpStream::connect(s.server).await.unwrap();
    tcp.write_all(handshake(&session).as_bytes()).await.unwrap();
    let mut got = Vec::new();
    while !got.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = tcp.read(&mut head).await.unwrap();
        assert!(n > 0);
        got.extend_from_slice(&head[..n]);
    }
    assert!(
        got.starts_with(b"HTTP/1.1 101"),
        "{}",
        String::from_utf8_lossy(&got)
    );
    tcp.write_all(b"hot reload").await.unwrap();
    let mut echo = [0u8; 10];
    tcp.read_exact(&mut echo).await.unwrap();
    assert_eq!(&echo, b"hot reload");
}

#[tokio::test]
async fn another_sandboxs_page_cannot_use_this_previews_cookie() {
    let s = setup().await;
    let mut c = Conn::new(&s).await;
    let session = sign_in(&s, &mut c, target(3000), HOST).await;
    let send = |c: &mut Conn, origin: &'static str| {
        let req = Request::post("/api/delete")
            .header("host", HOST)
            .header("cookie", session.clone())
            .header("sec-fetch-site", "same-site")
            .header("sec-fetch-mode", "no-cors")
            .header("origin", origin)
            .body(Empty::new())
            .unwrap();
        c.0.send_request(req)
    };
    let r = send(&mut c, "https://3000-aaaaaaaa.preview.example.net")
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    drop(r);
    let r = send(&mut c, "https://8000-k3x9ab2q.preview.example.net")
        .await
        .unwrap();
    assert_eq!(
        r.status(),
        StatusCode::OK,
        "the same sandbox's other port may"
    );
}

fn upgrade(session: &str, origin: &str) -> String {
    format!(
        "GET /hmr HTTP/1.1\r\nhost: {HOST}\r\norigin: {origin}\r\ncookie: {session}\r\nconnection: upgrade\r\nupgrade: websocket\r\nsec-websocket-version: 13\r\nsec-websocket-key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
    )
}

/// Opens a WebSocket through the preview server; the status line's code.
async fn websocket(s: &Setup, session: &str, origin: &str) -> (TcpStream, String) {
    let mut tcp = TcpStream::connect(s.server).await.unwrap();
    tcp.write_all(upgrade(session, origin).as_bytes())
        .await
        .unwrap();
    let mut got = Vec::new();
    let mut b = [0u8; 1024];
    while !got.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = tcp.read(&mut b).await.unwrap();
        assert!(n > 0, "closed after {got:?}");
        got.extend_from_slice(&b[..n]);
    }
    let code = String::from_utf8_lossy(&got[9..12]).into_owned();
    (tcp, code)
}

#[tokio::test]
async fn a_websocket_from_another_origin_is_refused() {
    let s = setup().await;
    let mut c = Conn::new(&s).await;
    let session = sign_in(&s, &mut c, target(3000), HOST).await;
    let (_, code) = websocket(&s, &session, "https://3000-aaaaaaaa.preview.example.net").await;
    assert_eq!(code, "403");
    let (_, code) = websocket(&s, &session, &format!("https://{HOST}")).await;
    assert_eq!(code, "101");
}

#[tokio::test]
async fn revoking_the_session_closes_its_open_websockets() {
    let s = setup().await;
    let mut c = Conn::new(&s).await;
    let session = sign_in(&s, &mut c, target(3000), HOST).await;
    let (mut ws, code) = websocket(&s, &session, &format!("https://{HOST}")).await;
    assert_eq!(code, "101");
    ws.write_all(b"ping").await.unwrap();
    let mut b = [0u8; 4];
    ws.read_exact(&mut b).await.unwrap();

    s.gate.keep_issuers(|_, _| false);
    let n = tokio::time::timeout(std::time::Duration::from_secs(5), ws.read(&mut b))
        .await
        .expect("the WebSocket is closed at once")
        .unwrap_or(0);
    assert_eq!(n, 0);
}

#[tokio::test]
async fn one_sandbox_cannot_take_every_tunnel() {
    let s = setup().await;
    let mut c = Conn::new(&s).await;
    let session = sign_in(&s, &mut c, target(3000), HOST).await;
    let mut open = Vec::new();
    for _ in 0..preview_host::MAX_PER_SANDBOX {
        let (ws, code) = websocket(&s, &session, &format!("https://{HOST}")).await;
        assert_eq!(code, "101");
        open.push(ws);
    }
    let (_, code) = websocket(&s, &session, &format!("https://{HOST}")).await;
    assert_eq!(code, "503");
    drop(open.pop());
    // The slot comes back once that WebSocket has closed.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let (ws, code) = websocket(&s, &session, &format!("https://{HOST}")).await;
        if code == "101" {
            open.push(ws);
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the slot never came back"
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn a_preview_of_another_machines_sandbox_is_checked_and_served_there() {
    let (s, workstation) = setup_two().await;
    let mut c = Conn::new(&s).await;
    let (r, _) = c.get(HOST, "/", None).await;
    assert_eq!(
        r.status(),
        StatusCode::UNAUTHORIZED,
        "machine-a's gate refuses"
    );

    let session = sign_in(&s, &mut c, target(3000), HOST).await;
    let (r, seen) = c
        .get(HOST, "/", Some(&format!("theme=dark; {session}")))
        .await;
    assert_eq!(r.status(), StatusCode::OK, "{seen}");
    assert!(seen.contains("host: localhost:3000\n"), "{seen}");
    assert!(seen.contains("cookie: theme=dark\n"), "{seen}");
    assert!(!seen.contains("dine_preview"), "{seen}");
    assert_eq!(
        s.fake.opened.lock().unwrap().len(),
        1,
        "machine-a's audit log"
    );
    assert_eq!(
        workstation.connects.load(Ordering::SeqCst),
        0,
        "workstation opens no tunnel"
    );
    assert_eq!(
        workstation.relays.load(Ordering::SeqCst),
        1,
        "one stream to machine-a, reused"
    );
}

#[tokio::test]
async fn a_websocket_to_another_machine_passes_and_ends_when_that_machine_revokes_it() {
    let (s, _) = setup_two().await;
    let mut c = Conn::new(&s).await;
    let session = sign_in(&s, &mut c, target(3000), HOST).await;
    let (mut ws, code) = websocket(&s, &session, &format!("https://{HOST}")).await;
    assert_eq!(code, "101");
    ws.write_all(b"ping").await.unwrap();
    let mut b = [0u8; 4];
    ws.read_exact(&mut b).await.unwrap();
    assert_eq!(&b, b"ping");

    s.gate.keep_issuers(|_, _| false);
    let n = tokio::time::timeout(std::time::Duration::from_secs(5), ws.read(&mut b))
        .await
        .expect("closed at once")
        .unwrap_or(0);
    assert_eq!(n, 0);
}

#[tokio::test]
async fn a_sandbox_no_machine_is_known_to_host_is_refused_here() {
    let (s, workstation) = setup_two().await;
    let mut c = Conn::new(&s).await;
    let (r, _) = c.get("3000-aaaaaaaa.preview.example.net", "/", None).await;
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(workstation.relays.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn only_the_proxys_address_may_connect() {
    let fake = Arc::new(Fake::default());
    *fake.addr.lock().unwrap() = Some(echo_port::serve().await);
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let s = Server::new(DOMAIN.into(), None, Arc::new(Gate::default()), fake);
    tokio::spawn(s.listen(l, vec!["192.0.2.1".parse().unwrap()]));
    let mut tcp = TcpStream::connect(addr).await.unwrap();
    let _ = tcp
        .write_all(format!("GET / HTTP/1.1\r\nhost: {HOST}\r\n\r\n").as_bytes())
        .await;
    let mut b = [0u8; 64];
    let n = tcp.read(&mut b).await.unwrap_or(0);
    assert_eq!(
        n,
        0,
        "closed without an answer: {:?}",
        String::from_utf8_lossy(&b[..n])
    );
}

/// What a browser sends when the address is typed, or a link followed, in a tab.
const NAVIGATE: &[(&str, &str)] = &[
    ("sec-fetch-mode", "navigate"),
    ("sec-fetch-dest", "document"),
    ("sec-fetch-site", "none"),
];

fn location(r: &Response<()>) -> &str {
    r.headers()["location"].to_str().unwrap()
}

#[tokio::test]
async fn opening_the_plain_address_without_a_session_signs_in_through_the_app() {
    let s = setup().await;
    let mut c = Conn::new(&s).await;
    let (r, _) = c.get_with(HOST, "/docs/a%20b?x=1&y=2", NAVIGATE).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        location(&r),
        "https://dine.example.com/preview-auth?host=3000-k3x9ab2q.preview.example.net&path=%2Fdocs%2Fa%2520b%3Fx%3D1%26y%3D2"
    );
    assert_eq!(r.headers()["cache-control"], "no-store");
    // An expired cookie, too.
    let mut h = NAVIGATE.to_vec();
    let stale = format!("{COOKIE}=0123");
    h.push(("cookie", &stale));
    let (r, _) = c.get_with(HOST, "/", &h).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    assert_eq!(s.fake.connects.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn only_a_top_level_page_load_is_sent_to_sign_in() {
    let s = setup().await;
    let mut c = Conn::new(&s).await;
    for h in [
        // A script, a style sheet, an API call.
        &[("sec-fetch-mode", "no-cors"), ("sec-fetch-dest", "script")][..],
        &[("sec-fetch-mode", "cors"), ("sec-fetch-dest", "empty")],
        // A frame: no sign-in flow inside another page.
        &[("sec-fetch-mode", "navigate"), ("sec-fetch-dest", "iframe")],
        // No fetch metadata: not a browser tab.
        &[],
    ] {
        let (r, _) = c.get_with(HOST, "/", h).await;
        assert_eq!(r.status(), StatusCode::UNAUTHORIZED, "{h:?}");
        assert!(r.headers().get("location").is_none(), "{h:?}");
    }
    // A form post that navigates is not a page load to come back to.
    let tcp = TcpStream::connect(s.server).await.unwrap();
    let (mut send, conn) = hyper::client::conn::http1::handshake(TokioIo::new(tcp))
        .await
        .unwrap();
    tokio::spawn(conn);
    let mut b = Request::post("/").header("host", HOST);
    for (n, v) in NAVIGATE {
        b = b.header(*n, *v);
    }
    let r = send
        .send_request(b.body(Empty::<Bytes>::new()).unwrap())
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn without_a_web_app_the_page_says_how_to_get_one() {
    let s = setup_with(None).await;
    let mut c = Conn::new(&s).await;
    let (r, body) = c.get_with(HOST, "/", NAVIGATE).await;
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    assert!(body.contains("DINE_APP_URL"), "{body}");
    assert!(body.contains("tap its port"), "{body}");
}

#[tokio::test]
async fn a_link_goes_on_to_the_page_asked_for_on_this_host_only() {
    let s = setup().await;
    let mut c = Conn::new(&s).await;
    for (next, to) in [
        ("%2Fdocs%2Fa%3Fx%3D1%26y%3D2", "/docs/a?x=1&y=2"),
        ("%2F", "/"),
        // Anywhere but a path here goes to the start page.
        ("%2F%2Fevil.example.com%2F", "/"),
        ("%2F%5Cevil.example.com", "/"),
        ("https%3A%2F%2Fevil.example.com%2F", "/"),
        ("%2Fa%0D%0ASet-Cookie%3A%20x%3D1", "/"),
        ("%2F__dine%2Fopen%3Ft%3D00", "/"),
    ] {
        let token = s.gate.issue(target(3000), None).unwrap();
        let (r, _) = c
            .get(HOST, &format!("{OPEN_PATH}?t={token}&next={next}"), None)
            .await;
        assert_eq!(r.status(), StatusCode::SEE_OTHER, "{next}");
        assert_eq!(location(&r), to, "{next}");
    }
}

#[tokio::test]
async fn the_sandbox_cannot_send_the_browser_to_sign_in() {
    let s = setup().await;
    let mut c = Conn::new(&s).await;
    let session = sign_in(&s, &mut c, target(3000), HOST).await;
    let (r, seen) = c.get(HOST, "/x-dine-sign-in", Some(&session)).await;
    assert_eq!(r.status(), StatusCode::OK, "{seen}");
    assert!(r.headers().get("x-dine-sign-in").is_none());
}

#[tokio::test]
async fn another_machines_sandbox_signs_in_through_the_app_the_proxys_machine_knows() {
    // The sandbox's machine knows no web app; the proxy's machine does.
    let (s, _) = setup_two_with(None, Some(APP)).await;
    let mut c = Conn::new(&s).await;
    let (r, _) = c.get_with(HOST, "/a", NAVIGATE).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    assert!(location(&r).starts_with("https://dine.example.com/preview-auth?host=3000-k3x9ab2q."));
    assert!(r.headers().get("x-dine-sign-in").is_none());
    // Not yet known anywhere: still signs in, so the app finds its machine.
    let (r, _) = c
        .get_with("3000-aaaaaaaa.preview.example.net", "/", NAVIGATE)
        .await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    // Only the sandbox's machine knows the app.
    let (s, _) = setup_two_with(Some(APP), None).await;
    let mut c = Conn::new(&s).await;
    let (r, _) = c.get_with(HOST, "/a", NAVIGATE).await;
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    // Neither does.
    let (s, _) = setup_two_with(None, None).await;
    let mut c = Conn::new(&s).await;
    let (r, body) = c.get_with(HOST, "/a", NAVIGATE).await;
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    assert!(body.contains("DINE_APP_URL"), "{body}");
    assert!(r.headers().get("x-dine-sign-in").is_none());
}

#[tokio::test]
async fn a_sign_in_mark_counts_only_on_a_refused_page_load() {
    // An older machine-a passes its sandbox's headers on, the mark included.
    let (s, workstation) = setup_two().await;
    let forged: Connect = Arc::new(|io| {
        tokio::spawn(async move {
            let svc = hyper::service::service_fn(|_req| async {
                Ok::<_, hyper::Error>(
                    Response::builder()
                        .header("x-dine-sign-in", "1")
                        .body(http_body_util::Full::new(Bytes::from("sandbox page")))
                        .unwrap(),
                )
            });
            let _ = hyper::server::conn::http1::Builder::new()
                .serve_connection(TokioIo::new(io), svc)
                .await;
        });
    });
    *workstation.other.lock().unwrap() = Some(forged);
    let mut c = Conn::new(&s).await;
    let (r, body) = c.get_with(HOST, "/", NAVIGATE).await;
    assert_eq!(r.status(), StatusCode::OK, "{body}");
    assert!(r.headers().get("x-dine-sign-in").is_none());
    let (r, _) = c
        .get_with(HOST, "/app.js", &[("sec-fetch-mode", "no-cors")])
        .await;
    assert_eq!(r.status(), StatusCode::OK);
    assert!(r.headers().get("location").is_none());
}
