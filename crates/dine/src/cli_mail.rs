//! `dine mail`: the mail server this machine sends the fleet's
//! notification emails through.

use clap::Subcommand;
use dine::client::Client;
use dine::paths::Paths;
use dine_proto::notify::{Security, Settings, Smtp};
use dine_proto::{Request, Response};
use std::io::Read;

#[derive(Subcommand)]
pub enum MailCmd {
    /// Show the mail server and where your email goes.
    Show,
    /// Send the fleet's email through this server, from this machine.
    /// The password is kept on this machine only.
    Set {
        /// e.g. smtp.example.com
        host: String,
        /// The sender, e.g. dine@example.com.
        #[arg(long)]
        from: String,
        #[arg(long, default_value_t = 587)]
        port: u16,
        /// TLS from the start instead of STARTTLS (usually port 465).
        #[arg(long)]
        tls: bool,
        /// The user name to sign in with; none for a server that needs none.
        #[arg(long, default_value = "")]
        user: String,
        /// Read the password from stdin (one line), e.g. from a password manager.
        #[arg(long)]
        password_stdin: bool,
    },
    /// Send a test email to your address now.
    Test,
    /// Turn email off and forget the password.
    Off,
}

pub async fn run(paths: &Paths, cmd: MailCmd) -> anyhow::Result<()> {
    let req = match cmd {
        MailCmd::Show => Request::NotifyGet,
        MailCmd::Set {
            host,
            from,
            port,
            tls,
            user,
            password_stdin,
        } => {
            let password = match password_stdin {
                true => {
                    let mut s = String::new();
                    std::io::stdin().read_to_string(&mut s)?;
                    Some(s.trim_end_matches(['\r', '\n']).to_owned())
                }
                false => None,
            };
            Request::SmtpSet {
                smtp: Some(Smtp {
                    host,
                    port,
                    security: if tls {
                        Security::Tls
                    } else {
                        Security::StartTls
                    },
                    username: user,
                    from,
                    machine: String::new(),
                }),
                password,
            }
        }
        MailCmd::Test => Request::SmtpTest,
        MailCmd::Off => Request::SmtpSet {
            smtp: None,
            password: None,
        },
    };
    let test = matches!(req, Request::SmtpTest);
    match Client::connect(&paths.socket).await?.request(&req).await? {
        Response::Notify { settings } => show(&settings),
        Response::Ok if test => println!("Sent. Check your inbox."),
        Response::Error { message } => anyhow::bail!(message),
        other => anyhow::bail!("unexpected reply {other:?}"),
    }
    Ok(())
}

fn show(s: &Settings) {
    match &s.smtp {
        Some(m) => {
            let sec = match m.security {
                Security::Tls => "TLS",
                Security::StartTls => "STARTTLS",
            };
            println!("server   {}:{} ({sec})", m.host, m.port);
            println!("from     {}", m.from);
            if !m.username.is_empty() {
                println!("user     {}", m.username);
            }
            println!("sent by  {}", m.machine);
            println!(
                "password {}",
                if s.password_here {
                    "kept on this machine"
                } else {
                    "not on this machine"
                }
            );
        }
        None => println!("No mail server: set one with dine mail set HOST --from ADDRESS"),
    }
    match &s.address {
        Some(a) => println!("your email goes to {a}"),
        None => println!("no address for you yet: set it in the app, Settings, Notifications"),
    }
}
