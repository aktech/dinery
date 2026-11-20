//! The activity line is what the terminal's screen shows, so it is read
//! from a screen model fed the agent's raw output.

use dine_guest::screen::Screen;

fn activity(cols: u16, rows: u16, out: &str) -> Option<String> {
    let mut s = Screen::new(cols, rows);
    s.feed(out.as_bytes());
    s.activity()
}

#[test]
fn the_last_printed_line_is_the_activity() {
    assert_eq!(
        activity(80, 24, "running 12 tests\r\ntest queue::retries ... ok\r\n").as_deref(),
        Some("test queue::retries ... ok")
    );
    assert_eq!(activity(80, 24, ""), None);
}

#[test]
fn colours_and_titles_leave_only_the_text() {
    let out =
        "\x1b]0;claude: api-server\x07\x1b[1;38;5;209m●\x1b[0m \x1b[1mBash\x1b[22m(make test)\r\n";
    assert_eq!(activity(80, 24, out).as_deref(), Some("● Bash(make test)"));
}

#[test]
fn a_carriage_return_progress_bar_shows_its_last_frame() {
    let out = "Downloading\r\n 10% [##        ]\r 55% [#####     ]\r100% [##########] done";
    assert_eq!(
        activity(80, 24, out).as_deref(),
        Some("100% [##########] done")
    );
    // A shorter redraw erases the rest of the old frame itself.
    let out = "fetching objects: 1234/5000\r\x1b[Kfetched\r\n";
    assert_eq!(activity(80, 24, out).as_deref(), Some("fetched"));
}

#[test]
fn spinner_frames_never_pile_up() {
    let mut s = Screen::new(80, 24);
    for f in ["⠋", "⠙", "⠹", "⠸"] {
        s.feed(format!("\r{f} Installing dependencies").as_bytes());
    }
    assert_eq!(s.activity().as_deref(), Some("Installing dependencies"));
    s.feed("\r\x1b[2K".as_bytes());
    assert_eq!(s.activity(), None);
}

#[test]
fn a_cursor_up_redraw_shows_the_new_frame_not_the_old_one() {
    // Ink, which Claude Code draws with, erases its last frame line by line
    // going up, then writes the next frame in its place.
    let mut s = Screen::new(60, 12);
    s.feed("● Reading the schema\r\n\r\n✻ Thinking… (1s · esc to interrupt)\r\n".as_bytes());
    let erase_two = "\x1b[2K\x1b[1A\x1b[2K\x1b[1A\x1b[2K\x1b[G";
    s.feed(
        format!("{erase_two}● Read(db/schema.sql)\r\n\r\n✶ Thinking… (2s · esc to interrupt)\r\n")
            .as_bytes(),
    );
    assert_eq!(
        s.activity().as_deref(),
        Some("Thinking… (2s · esc to interrupt)")
    );
}

#[test]
fn claude_codes_input_box_and_hints_are_skipped() {
    let out = concat!(
        "\x1b[38;5;209m●\x1b[0m The migration is ready and the tests pass.\r\n\r\n",
        "\x1b[2m╭──────────────────────────────────────╮\x1b[0m\r\n",
        "\x1b[2m│\x1b[0m > \x1b[7m \x1b[0m                                  \x1b[2m│\x1b[0m\r\n",
        "\x1b[2m╰──────────────────────────────────────╯\x1b[0m\r\n",
        "  ⏵⏵ bypass permissions on (shift+tab to cycle)",
    );
    assert_eq!(
        activity(40, 24, out).as_deref(),
        Some("● The migration is ready and the tests pass.")
    );
    // Newer versions draw the input between two rules.
    let out = concat!(
        "✻ Thinking… (3s · esc to interrupt)\r\n\r\n",
        "────────────────────────────────────────\r\n",
        "> \r\n",
        "────────────────────────────────────────\r\n",
        "  ? for shortcuts",
    );
    assert_eq!(
        activity(40, 24, out).as_deref(),
        Some("Thinking… (3s · esc to interrupt)")
    );
    // Claude Code 2.1 as seen in a sandbox: Ink positions each word with
    // column moves, and up to four hint rows sit under the input.
    let out = concat!(
        "\x1b[38;2;153;153;153m✻\x1b[3GWorked\x1b[10Gfor\x1b[14G0s\x1b[17G·\x1b[19Gdone\x1b[24G7:56\x1b[29GPM\x1b[39m\r\n\r\n",
        "\x1b[38;2;136;136;136m────────────────────────────────────────────────────────────\x1b[39m\r\n",
        "❯\u{a0}\x1b[7m \x1b[27m\r\n",
        "\x1b[38;2;136;136;136m────────────────────────────────────────────────────────────\x1b[39m\r\n",
        "\x1b[3G⏵⏵\x1b[6Gbypass\x1b[13Gpermissions\x1b[25Gon (shift+tab to cycle) · ← for agents\r\n",
        "\x1b[41G◐\x1b[43Gmedium\x1b[50G·\x1b[52G/effort\r\n",
        "\x1b[45GAuto-updating…\r\n",
        "\x1b[3G✘ Auto-update failed: no write permission to npm prefix\r\n",
    );
    assert_eq!(
        activity(60, 30, out).as_deref(),
        Some("Worked for 0s · done 7:56 PM")
    );
}

#[test]
fn a_box_with_text_inside_shows_the_text() {
    let out = "╭────────────────────╮\r\n│ ❯ 1. Yes           │\r\n│   2. No            │\r\n╰────────────────────╯\r\n";
    assert_eq!(activity(22, 10, out).as_deref(), Some("2. No"));
}

#[test]
fn a_full_screen_program_shows_its_screen_and_then_the_shell_again() {
    let mut s = Screen::new(80, 24);
    s.feed(b"$ htop\r\n");
    s.feed(b"\x1b[?1049h\x1b[H\x1b[2J  PID USER  CPU%\x1b[2;1H  42 dine  99.0");
    assert_eq!(s.activity().as_deref(), Some("42 dine 99.0"));
    s.feed(b"\x1b[?1049l");
    assert_eq!(s.activity().as_deref(), Some("$ htop"));
}

#[test]
fn wide_characters_take_two_columns() {
    // Each CJK character is two columns wide, so moving to column 7 lands
    // after the third one, where the overwrite starts.
    let out = "日本語のテキスト\x1b[7G変更";
    assert_eq!(activity(80, 24, out).as_deref(), Some("日本語変更キスト"));
    assert_eq!(
        activity(80, 24, "✅ done 🎉\r\n").as_deref(),
        Some("✅ done 🎉")
    );
}

#[test]
fn a_line_that_wraps_is_one_line_cut_to_the_limit() {
    let long = "word ".repeat(60);
    let s = activity(80, 24, &format!("{long}\r\n")).unwrap();
    assert!(s.starts_with("word word"), "{s:?}");
    assert_eq!(s.chars().count(), dine_proto::activity::MAX_CHARS);
    assert!(s.ends_with('…'));
}

#[test]
fn the_newest_line_wins_after_the_screen_scrolls() {
    let out: String = (0..100).map(|i| format!("line {i}\r\n")).collect();
    assert_eq!(activity(80, 24, &out).as_deref(), Some("line 99"));
}

#[test]
fn any_output_and_any_size_never_panic() {
    // The agent controls every byte; a panic here would end its session.
    let pieces: &[&[u8]] = &[
        b"\x1b[",
        b"999",
        b";",
        b"0",
        b"A",
        b"B",
        b"C",
        b"D",
        b"H",
        b"J",
        b"K",
        b"L",
        b"M",
        b"P",
        b"@",
        b"X",
        b"S",
        b"T",
        b"r",
        b"?1049h",
        b"?1049l",
        b"?47h",
        b"\x1b7",
        b"\x1b8",
        b"\x1bM",
        b"\x1bD",
        b"\x1bc",
        b"\r",
        b"\n",
        b"\t",
        b"\x08",
        "日".as_bytes(),
        b"x",
        "🎉".as_bytes(),
        b"\xff",
        b"\x1b]0;t",
        b"\x07",
        b"s",
        b"u",
        b"G",
        b"d",
        b"E",
        b"F",
    ];
    let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for _ in 0..200 {
        let mut s = Screen::new((next() % 6) as u16, (next() % 6) as u16);
        for _ in 0..400 {
            s.feed(pieces[(next() as usize) % pieces.len()]);
            if next() % 50 == 0 {
                s.resize((next() % 300) as u16, (next() % 80) as u16);
            }
        }
        let _ = s.activity();
    }
}

#[test]
fn a_resize_keeps_the_bottom_of_the_screen() {
    let mut s = Screen::new(80, 24);
    s.feed(b"first\r\nsecond\r\nthird");
    s.resize(40, 2);
    assert_eq!(s.activity().as_deref(), Some("third"));
    s.feed(b"\r\nfourth");
    assert_eq!(s.activity().as_deref(), Some("fourth"));
}
