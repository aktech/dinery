use dine::attach::OscFilter;

fn run(chunks: &[&[u8]]) -> Vec<u8> {
    let mut f = OscFilter::default();
    chunks.iter().flat_map(|c| f.feed(c)).collect()
}

#[test]
fn clipboard_writes_are_dropped_whole_even_when_split() {
    let evil = b"\x1b]52;c;ZWNobyBwd25lZA==\x07";
    assert_eq!(run(&[b"a", evil, b"b"]), b"ab");
    let st = b"\x1b]52;c;ZWNobyBwd25lZA==\x1b\\";
    for cut in 1..st.len() {
        let (x, y) = st.split_at(cut);
        assert_eq!(run(&[b"a", x, y, b"b"]), b"ab", "cut at {cut}");
    }
}

#[test]
fn other_output_and_escape_sequences_pass_through() {
    let title = b"\x1b]0;my title\x07";
    let color = b"\x1b[31mred\x1b[0m";
    assert_eq!(run(&[title, color]), [&title[..], &color[..]].concat());
    assert_eq!(
        run(&[b"\x1b]", b"8;;https://example.com\x1b\\link"]),
        b"\x1b]8;;https://example.com\x1b\\link"
    );
}
