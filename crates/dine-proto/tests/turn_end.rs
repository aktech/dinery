//! Telling a turn that ended on an API, auth or network error from one that
//! finished, from the agent's screen.

use dine_proto::turn_end::{ErrorKind, error};

/// A Claude Code screen: the transcript, then the input box and footer.
fn claude(transcript: &str) -> String {
    format!(
        "{transcript}\n\n\
         ────────────────────────────────────────────────────────────────\n\
         > \n\
         ────────────────────────────────────────────────────────────────\n\
         \u{23f5}\u{23f5} bypass permissions on (shift+tab to cycle)\n"
    )
}

#[test]
fn claude_code_401_is_an_auth_error() {
    let screen = claude(
        "> fix the flaky test\n\n\
         \u{25cf} I'll look at the test first.\n\n\
         \u{25cf} Bash(cargo test -p dine-proto)\n  \u{23bf}  running 12 tests\n\n\
         \u{23bf}  API Error: 401 {\"type\":\"error\",\"error\":{\"type\":\"authentication_error\",\"message\":\"OAuth token has expired.\"}}",
    );
    let e = error(&screen).expect("an error");
    assert_eq!(e.kind, ErrorKind::Auth);
    assert!(e.line.starts_with("\u{23bf}  API Error: 401"), "{}", e.line);
}

/// A Codex screen: the transcript, then the composer and its footer.
fn codex(transcript: &str) -> String {
    format!(
        "{transcript}\n\n\
         \u{203a} Ask Codex to do anything\n\n  \
         ? for shortcuts                                  100% context left\n"
    )
}

fn kind(screen: &str) -> Option<ErrorKind> {
    error(screen).map(|e| e.kind)
}

fn claude_error(line: &str) -> Option<ErrorKind> {
    kind(&claude(&format!(
        "\u{25cf} Working on it.\n\n  \u{23bf}  {line}"
    )))
}

fn codex_error(line: &str) -> Option<ErrorKind> {
    kind(&codex(&format!(
        "\u{2022} Ran cargo test\n  \u{2514} ok\n\n\u{25a0} {line}"
    )))
}

#[test]
fn claude_code_auth_errors() {
    for line in [
        "API Error: 403 {\"type\":\"error\",\"error\":{\"type\":\"permission_error\"}}",
        "API Error: 401 Invalid API key \u{b7} Please run /login",
        "Please run /login \u{b7} API Error: 401 Invalid authentication credentials",
        "Failed to authenticate. API Error: 401 Invalid authentication credentials",
        "Authentication error \u{b7} This may be a temporary network issue, please try again",
    ] {
        assert_eq!(claude_error(line), Some(ErrorKind::Auth), "{line}");
    }
}

#[test]
fn claude_code_rate_limits() {
    for line in [
        "API Error: 429 {\"type\":\"error\",\"error\":{\"type\":\"rate_limit_error\"}}",
        "API Error: Request rejected (429) \u{b7} this may be a temporary capacity issue.",
        "API Error: Server is temporarily limiting requests (not your usage limit) \u{b7} resets 3pm",
        "You've hit your session limit \u{b7} resets 3pm",
    ] {
        assert_eq!(claude_error(line), Some(ErrorKind::RateLimit), "{line}");
    }
}

#[test]
fn claude_code_server_errors() {
    for line in [
        "API Error: 500 {\"type\":\"error\",\"error\":{\"type\":\"api_error\",\"message\":\"Internal server error\"}}",
        "API Error: 529 {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}",
        "API Error: Repeated 529 Overloaded errors. The API is at capacity \u{2014} this is usually temporary.",
        "API Error: Server error mid-response. The response above may be incomplete.",
    ] {
        assert_eq!(claude_error(line), Some(ErrorKind::Server), "{line}");
    }
}

#[test]
fn claude_code_network_errors() {
    for line in [
        "API Error: Connection error.",
        "API Error: Unable to connect to API (ECONNRESET)",
        "API Error: Connection refused \u{2014} a firewall or proxy may be blocking it (ECONNREFUSED)",
        "API Error: Can't reach the API server \u{2014} check your internet or DNS (ENOTFOUND)",
        "API Error: Request timed out. Check your internet connection and proxy settings",
        "API Error: Connection to the API was lost (ETIMEDOUT). This is usually temporary \u{2014} try again.",
        "API Error: Connection lost before a response was produced. Try again.",
        "API Error: The response stopped arriving. The response above may be incomplete.",
        "API Error: fetch failed",
    ] {
        assert_eq!(claude_error(line), Some(ErrorKind::Network), "{line}");
    }
}

#[test]
fn claude_code_errors_a_retry_does_not_fix_are_not_reported() {
    for line in [
        "API Error: 400 duplicate tool_use ID in conversation history.",
        "API Error: Request was aborted.",
        "API Error: The model has reached its context window limit.",
    ] {
        assert_eq!(claude_error(line), None, "{line}");
    }
}

#[test]
fn codex_errors() {
    for (line, want) in [
        (
            "unexpected status 401 Unauthorized: {\"error\":{\"message\":\"Your authentication token has expired.\"}}",
            ErrorKind::Auth,
        ),
        (
            "Your access token could not be refreshed because your refresh token has expired. Please log out and sign in again.",
            ErrorKind::Auth,
        ),
        (
            "unexpected status 429 Too Many Requests: rate limited",
            ErrorKind::RateLimit,
        ),
        (
            "exceeded retry limit, last status: 429 Too Many Requests",
            ErrorKind::RateLimit,
        ),
        (
            "You\u{2019}ve hit your usage limit. Upgrade to Plus to continue using Codex",
            ErrorKind::RateLimit,
        ),
        (
            "unexpected status 500 Internal Server Error: oops",
            ErrorKind::Server,
        ),
        (
            "exceeded retry limit, last status: 502 Bad Gateway",
            ErrorKind::Server,
        ),
        (
            "We\u{2019}re currently experiencing high demand, which may cause temporary errors.",
            ErrorKind::Server,
        ),
        (
            "stream disconnected before completion: error sending request for url (https://chatgpt.com/backend-api/codex/responses)",
            ErrorKind::Network,
        ),
        (
            "error sending request for url (https://api.openai.com/v1/responses)",
            ErrorKind::Network,
        ),
    ] {
        assert_eq!(codex_error(line), Some(want), "{line}");
    }
}

#[test]
fn codex_content_filter_is_not_a_transient_error() {
    assert_eq!(
        codex_error(
            "stream disconnected before completion: Incomplete response returned, reason: content_filter"
        ),
        None
    );
}

#[test]
fn a_finished_answer_is_not_an_error() {
    let screen = claude(
        "> fix the 401 handling\n\n\
         \u{25cf} I fixed the 401 handling: an expired token now triggers a refresh.\n\
         \u{25cf} I also improved API error handling so `API Error: 500` responses retry.\n\
         \x20 The client no longer reports \"rate_limit_error\" as a crash.\n\
         \x20   if status == 401 { return Err(ApiError::Auth) } // ECONNRESET too\n\
         \x20   let msg = \"API Error: 401\";",
    );
    assert_eq!(error(&screen), None);
}

#[test]
fn an_error_above_the_last_30_lines_is_history() {
    let mut transcript =
        String::from("\u{23bf}  API Error: 401 Invalid authentication credentials\n\n");
    for n in 0..40 {
        transcript.push_str(&format!("\u{25cf} step {n} done\n"));
    }
    assert_eq!(error(&claude(&transcript)), None);
}

#[test]
fn the_last_error_on_screen_wins() {
    let screen = claude(
        "\u{23bf}  API Error: 401 Invalid authentication credentials\n\
         > continue\n\
         \u{23bf}  API Error: Connection error.",
    );
    assert_eq!(kind(&screen), Some(ErrorKind::Network));
}

#[test]
fn the_reported_line_is_cut_to_200_bytes_on_a_char_boundary() {
    let long = format!("API Error: 500 x{}", "\u{e9}".repeat(300));
    let e = error(&claude(&format!("\u{23bf}  {long}"))).expect("an error");
    assert_eq!(e.kind, ErrorKind::Server);
    // 21 bytes of prefix, then two-byte chars: 199 is the last boundary.
    assert_eq!(e.line.len(), 199);
}
