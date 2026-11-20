//! The SMTP conversation, against a scripted server on a socket pair.

use data_encoding::BASE64;
use dine::notify::smtp::{Io, Login, SmtpError, converse};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;

/// Runs a fake server that answers `ehlo` to EHLO, 235/250/354 to the rest,
/// and records every line it got.
fn server(
    ehlo: &'static str,
    rcpt: &'static str,
) -> (UnixStream, std::thread::JoinHandle<Vec<String>>) {
    let (client, srv) = UnixStream::pair().unwrap();
    let t = std::thread::spawn(move || {
        let mut w = srv.try_clone().unwrap();
        let mut r = BufReader::new(srv);
        let mut got = Vec::new();
        w.write_all(b"220 mail.example.com ready\r\n").unwrap();
        let mut in_data = false;
        loop {
            let mut line = String::new();
            if r.read_line(&mut line).unwrap() == 0 {
                break;
            }
            let line = line.trim_end_matches("\r\n").to_owned();
            got.push(line.clone());
            if in_data {
                if line == "." {
                    in_data = false;
                    w.write_all(b"250 queued\r\n").unwrap();
                }
                continue;
            }
            let reply: &str = match line.split(' ').next().unwrap() {
                "EHLO" => ehlo,
                "AUTH" if line.starts_with("AUTH LOGIN") => "334 VXNlcm5hbWU6\r\n",
                "AUTH" => "235 ok\r\n",
                "MAIL" => "250 ok\r\n",
                "RCPT" => rcpt,
                "DATA" => {
                    in_data = true;
                    "354 go on\r\n"
                }
                "QUIT" => {
                    let _ = w.write_all(b"221 bye\r\n");
                    break;
                }
                // The two lines of AUTH LOGIN.
                _ if got.iter().any(|l| l.starts_with("AUTH LOGIN")) && got.len() % 2 == 1 => {
                    "334 UGFzc3dvcmQ6\r\n"
                }
                _ => "235 ok\r\n",
            };
            w.write_all(reply.as_bytes()).unwrap();
        }
        got
    });
    (client, t)
}

const PLAIN: &str = "250-mail.example.com\r\n250-AUTH PLAIN LOGIN\r\n250 8BITMIME\r\n";
const LOGIN_ONLY: &str = "250-mail.example.com\r\n250 AUTH LOGIN\r\n";
const OK: &str = "250 ok\r\n";

fn login() -> Option<Login<'static>> {
    Some(Login {
        username: "alice@example.com",
        password: "s3cret-pw",
    })
}

fn boxed(s: UnixStream) -> Box<dyn Io> {
    Box::new(s)
}

#[test]
fn a_message_is_sent_after_signing_in_with_auth_plain() {
    let (c, t) = server(PLAIN, OK);
    converse(
        boxed(c),
        None,
        login(),
        "dine@example.com",
        "bob@example.com",
        b"Subject: hi\r\n\r\nbody\r\n",
    )
    .unwrap();
    let got = t.join().unwrap();
    let auth = format!(
        "AUTH PLAIN {}",
        BASE64.encode(b"\0alice@example.com\0s3cret-pw")
    );
    assert_eq!(got[0].split(' ').next(), Some("EHLO"));
    assert_eq!(got[1], auth);
    assert_eq!(got[2], "MAIL FROM:<dine@example.com>");
    assert_eq!(got[3], "RCPT TO:<bob@example.com>");
    assert_eq!(got[4], "DATA");
    assert_eq!(&got[5..9], ["Subject: hi", "", "body", "."]);
    assert_eq!(got[9], "QUIT");
}

#[test]
fn a_line_starting_with_a_dot_is_doubled_so_it_cannot_end_the_message() {
    let (c, t) = server(PLAIN, OK);
    converse(
        boxed(c),
        None,
        None,
        "dine@example.com",
        "bob@example.com",
        b".\r\n..x\r\n",
    )
    .unwrap();
    let got = t.join().unwrap();
    let data = got.iter().position(|l| l == "DATA").unwrap();
    assert_eq!(&got[data + 1..data + 4], ["..", "...x", "."]);
}

#[test]
fn a_server_offering_only_auth_login_gets_login() {
    let (c, t) = server(LOGIN_ONLY, OK);
    converse(
        boxed(c),
        None,
        login(),
        "dine@example.com",
        "bob@example.com",
        b"x\r\n",
    )
    .unwrap();
    let got = t.join().unwrap();
    assert_eq!(got[1], "AUTH LOGIN");
    assert_eq!(got[2], BASE64.encode(b"alice@example.com"));
    assert_eq!(got[3], BASE64.encode(b"s3cret-pw"));
}

#[test]
fn a_refused_recipient_is_a_permanent_error_with_the_servers_words() {
    let (c, t) = server(PLAIN, "550 5.1.1 no such user\r\n");
    let e = converse(
        boxed(c),
        None,
        None,
        "dine@example.com",
        "nobody@example.com",
        b"x\r\n",
    )
    .unwrap_err();
    drop(t);
    assert!(e.permanent(), "{e}");
    assert!(e.to_string().contains("no such user"), "{e}");
}

#[test]
fn without_starttls_on_offer_the_password_is_never_sent() {
    let (c, t) = server(PLAIN, OK);
    let upgrade = |_: Box<dyn Io>| -> std::io::Result<Box<dyn Io>> { unreachable!() };
    let e = converse(
        boxed(c),
        Some(&upgrade),
        login(),
        "dine@example.com",
        "bob@example.com",
        b"x\r\n",
    )
    .unwrap_err();
    assert!(matches!(e, SmtpError::NoStartTls), "{e}");
    let got = t.join().unwrap();
    assert!(got.iter().all(|l| !l.starts_with("AUTH")), "{got:?}");
}
