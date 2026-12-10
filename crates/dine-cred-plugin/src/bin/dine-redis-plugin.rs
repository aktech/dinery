//! dine's reference credential plug-in for Redis. dined runs it with its
//! socket on fd 3; see `dine_cred_plugin::redis` for what it does and
//! plugins/redis/README.md for installing it.

use dine_cred_plugin::redis::{Config, session};
use std::process::ExitCode;
use std::sync::Arc;

fn main() -> ExitCode {
    let (plugin, start) = match dine_cred_plugin::connect() {
        Ok(connected) => connected,
        Err(e) => {
            eprintln!("dine-redis-plugin: {e}");
            return ExitCode::FAILURE;
        }
    };
    let config = match Config::from_start(&start) {
        Ok(config) => Arc::new(config),
        Err(e) => {
            plugin.fatal(&e);
            eprintln!("dine-redis-plugin: {e}");
            return ExitCode::FAILURE;
        }
    };
    let placeholder = start.placeholder.clone();
    drop(start);
    let served = plugin.serve(move |s| {
        let reason = session(&s.client, &config, &placeholder, |host, port| {
            s.dial(host, port)
        });
        s.end(&reason);
    });
    match served {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("dine-redis-plugin: {e}");
            ExitCode::FAILURE
        }
    }
}
