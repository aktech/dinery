use dine_guest::program_status::{ProgramStatus, REPLY, Report};
use dine_proto::AgentStatus::*;

fn feed(chunks: &[&[u8]]) -> Vec<Report> {
    let mut p = ProgramStatus::default();
    chunks.iter().flat_map(|c| p.feed(c)).collect()
}

#[test]
fn each_state_maps_to_a_dine_status() {
    for (state, want) in [
        ("working", Working),
        ("blocked", NeedsInput),
        ("idle", Idle),
        ("done", Idle),
        ("error", Idle),
    ] {
        let seq = format!("\x1b]7501;state={state}\x1b\\");
        assert_eq!(feed(&[seq.as_bytes()]), [Report::Status(want)], "{state}");
    }
}

#[test]
fn reports_end_with_bel_or_st_and_may_be_split_anywhere() {
    let seq = b"x\x1b]7501;app=pi:state=blocked:kind=question:msg=SGk\x07y";
    for cut in 0..seq.len() {
        let (a, b) = seq.split_at(cut);
        assert_eq!(feed(&[a, b]), [Report::Status(NeedsInput)], "cut at {cut}");
    }
}

#[test]
fn whitespace_is_trimmed_and_the_last_state_wins() {
    assert_eq!(
        feed(&[b"\x1b]7501; state = idle : state=working \x1b\\"]),
        [Report::Status(Working)]
    );
}

#[test]
fn unknown_states_child_records_clears_and_other_sequences_say_nothing() {
    for seq in [
        &b"\x1b]7501;state=sleeping\x1b\\"[..],
        b"\x1b]7501;id=build/test:state=working\x1b\\",
        b"\x1b]7501;state=clear\x1b\\",
        b"\x1b]7501;kind=question\x1b\\",
        b"\x1b]0;title\x07",
        b"\x1b]75011;state=working\x07",
        b"\x1b[31mred\x1b[0m state=working",
    ] {
        assert_eq!(feed(&[seq]), [], "{:?}", String::from_utf8_lossy(seq));
    }
}

#[test]
fn an_oversized_report_is_discarded_whole() {
    let mut seq = b"\x1b]7501;state=working:msg=".to_vec();
    seq.extend(std::iter::repeat_n(b'A', 5000));
    seq.extend(b"\x1b\\");
    assert_eq!(feed(&[&seq]), []);
    // and the scanner is still in step afterwards
    assert_eq!(
        feed(&[&seq, b"\x1b]7501;state=idle\x07"]),
        [Report::Status(Idle)]
    );
}

#[test]
fn the_support_query_is_reported_but_a_reply_is_not() {
    assert_eq!(feed(&[b"\x1b]7501;?\x1b\\"]), [Report::Query]);
    assert_eq!(feed(&[b"\x1b]7501;?\x07"]), [Report::Query]);
    // Our own reply, echoed back by a terminal in echo mode, must not
    // look like another query, or the two would answer each other forever.
    assert_eq!(feed(&[REPLY]), []);
}

#[test]
fn an_escape_inside_a_sequence_starts_over() {
    assert_eq!(
        feed(&[b"\x1b]7501;state=working\x1b]7501;state=blocked\x07"]),
        [Report::Status(NeedsInput)]
    );
}
