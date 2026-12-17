use super::*;

fn chars(text: &str) -> Vec<char> {
    text.chars().collect()
}

/// A short message, so the width budget is dominated by the window itself.
const MSG: usize = 20;

#[test]
fn short_lines_are_not_windowed() {
    let source = chars("This is an test.\nSecond line.\n");
    let lines = SourceLines::new(&source);

    assert!(
        lines
            .window_for_lint(&source, &Span::new(8, 10), "input.md", MSG)
            .is_none()
    );
}

#[test]
fn long_lines_elsewhere_do_not_window_short_lints() {
    let source = chars(&format!("This is an test.\n{}\n", "x".repeat(500)));
    let lines = SourceLines::new(&source);

    assert!(
        lines
            .window_for_lint(&source, &Span::new(8, 10), "input.md", MSG)
            .is_none()
    );
}

#[test]
fn long_lines_are_windowed_around_the_lint() {
    let mut text = "a".repeat(400);
    text.push_str(" an test ");
    text.push_str(&"b".repeat(400));
    text.push('\n');
    let source = chars(&text);
    let lines = SourceLines::new(&source);

    let window = lines
        .window_for_lint(&source, &Span::new(401, 408), "input.md", MSG)
        .expect("a lint on a long line should be windowed");

    let window_chars: Vec<char> = window.text.chars().collect();
    assert!(window_chars.first() == Some(&'…') || window_chars.last() == Some(&'…'));
    assert_eq!(
        window_chars[window.span.clone()].iter().collect::<String>(),
        "an test"
    );
    assert_eq!(window.id, "input.md");
}

#[test]
fn windowed_labels_fit_the_width_budget() {
    let mut text = "a".repeat(400);
    text.push_str(" an test ");
    text.push_str(&"b".repeat(400));
    let source = chars(&text);
    let lines = SourceLines::new(&source);

    let window = lines
        .window_for_lint(&source, &Span::new(401, 408), "input.md", MSG)
        .expect("a lint on a long line should be windowed");

    // Rendered width is gutter + span end + connector + message.
    let window_chars: Vec<char> = window.text.chars().collect();
    let span_end = window.span.end;
    assert!(
        window_chars.len() <= MAX_LINE_LEN,
        "window is {} columns",
        window_chars.len()
    );
    assert!(
        lines.gutter_width() + span_end + 3 + MSG <= MAX_LINE_LEN,
        "label would be {} columns",
        lines.gutter_width() + span_end + 3 + MSG
    );
}

#[test]
fn wide_spans_are_cut_to_fit() {
    // One long sentence: the lint spans the whole line, far more than any terminal.
    let source = chars(&"a".repeat(600));
    let lines = SourceLines::new(&source);

    let window = lines
        .window_for_lint(&source, &Span::new(0, 600), "input.md", 72)
        .expect("a lint on a long line should be windowed");

    let window_chars: Vec<char> = window.text.chars().collect();
    assert_eq!(window_chars.last(), Some(&'…'));
    assert!(
        window.span.end + lines.gutter_width() + 3 + 72 <= MAX_LINE_LEN,
        "label would be {} columns",
        window.span.end + lines.gutter_width() + 3 + 72
    );
}

#[test]
fn a_long_message_still_leaves_room_for_the_span() {
    let source = chars(&"a".repeat(600));
    let lines = SourceLines::new(&source);

    // Wider than any terminal: the window keeps a readable floor rather than collapsing.
    let window = lines
        .window_for_lint(&source, &Span::new(0, 600), "input.md", 182)
        .expect("a lint on a long line should be windowed");

    let window_chars: Vec<char> = window.text.chars().collect();
    // The arrow runs two characters past the span, and that is what the floor bounds.
    let arrow = drawn_width(&window_chars, 0..window.span.end) + 2;
    assert!(arrow >= MIN_WINDOW, "window collapsed to {arrow} columns");
}

#[test]
fn windows_on_later_lines_are_padded_to_keep_line_numbers_absolute() {
    let mut text = "first line\n".to_owned();
    text.push_str(&"a".repeat(400));
    text.push_str(" an test ");
    text.push_str(&"b".repeat(400));
    let source = chars(&text);
    let lines = SourceLines::new(&source);
    let lint_start = 401 + 11;
    let lint_end = lint_start + "an test".len();

    let window = lines
        .window_for_lint(&source, &Span::new(lint_start, lint_end), "input.md", MSG)
        .expect("a lint on a long line should be windowed");

    assert_eq!(window.text.chars().take(2).collect::<String>(), "\n…");
    let window_chars: Vec<char> = window.text.chars().collect();
    let rendered: String = window_chars[window.span.clone()].iter().collect();
    assert_eq!(rendered, "an test");
    assert_eq!(
        window_chars[..window.span.start]
            .iter()
            .filter(|&&c| c == '\n')
            .count(),
        1
    );
}

#[test]
fn tabs_advance_to_the_next_tab_stop() {
    let source = chars(&format!("\t{}", "x".repeat(300)));
    let lines = SourceLines::new(&source);

    let window = lines
        .window_for_lint(&source, &Span::new(1, 301), "input.md", MSG)
        .expect("a lint on a long line should be windowed");

    let window_chars: Vec<char> = window.text.chars().collect();
    assert!(
        drawn_width(&window_chars, 0..window.span.end) + lines.gutter_width() + 1 + MSG
            <= MAX_LINE_LEN
    );
}

#[test]
fn wide_characters_count_two_columns() {
    let source = chars(&format!("{} an test", "漢".repeat(200)));
    let lines = SourceLines::new(&source);

    let window = lines
        .window_for_lint(&source, &Span::new(400, 407), "input.md", MSG)
        .expect("a lint on a long line should be windowed");

    let window_chars: Vec<char> = window.text.chars().collect();
    assert!(
        drawn_width(&window_chars, 0..window.span.end) + lines.gutter_width() + 1 + MSG
            <= MAX_LINE_LEN
    );
}

#[test]
fn spans_touching_a_long_line_are_windowed() {
    let source = chars(&format!("short\n{}\n", "x".repeat(300)));
    let lines = SourceLines::new(&source);

    let window = lines
        .window_for_lint(&source, &Span::new(0, 305), "input.md", MSG)
        .expect("a span reaching a long line should be windowed");
    assert!(window.span.start == 0);
    assert!(window.span.end <= MAX_LINE_LEN);
}

#[test]
fn out_of_bounds_spans_are_clamped() {
    let source = chars("This is an test.\n");
    let lines = SourceLines::new(&source);

    assert!(
        lines
            .window_for_lint(&source, &Span::new(0, 10_000), "input.md", MSG)
            .is_none()
    );
}

#[test]
fn multiline_spans_clamp_to_the_first_line() {
    let source = chars("first line\nsecond line\n");
    let lines = SourceLines::new(&source);

    assert_eq!(
        lines.clamp_to_line(&source, &Span::new(3, 15)),
        Span::new(3, 10)
    );
}

#[test]
fn single_line_spans_are_unchanged() {
    let source = chars("first line\nsecond line\n");
    let lines = SourceLines::new(&source);

    assert_eq!(
        lines.clamp_to_line(&source, &Span::new(12, 18)),
        Span::new(12, 18)
    );
}

#[test]
fn clamping_handles_out_of_bounds_spans() {
    let source = chars("first line\n");
    let lines = SourceLines::new(&source);

    assert_eq!(
        lines.clamp_to_line(&source, &Span::new(3, 10_000)),
        Span::new(3, 10)
    );
    assert_eq!(
        lines.clamp_to_line(&source, &Span::new(10_000, 20_000)),
        Span::new(11, 11)
    );
}

#[test]
fn every_line_separator_splits_like_ariadne() {
    for separator in ['\n', '\r', '\x0b', '\x0c', '\u{85}', '\u{2028}', '\u{2029}'] {
        let source = chars(&format!("one{separator}two{separator}three"));
        let lines = SourceLines::new(&source);
        assert_eq!(lines.starts.len(), 3, "separator {separator:?}");
        assert_eq!(lines.line_range(1), 4..7, "separator {separator:?}");
    }
}

#[test]
fn crlf_is_one_terminator() {
    let source = chars("one\r\ntwo\r\n");
    let lines = SourceLines::new(&source);
    assert_eq!(lines.starts, vec![0, 5, 10]);
    assert_eq!(lines.line_range(0), 0..3);
    assert_eq!(lines.line_range(1), 5..8);
}

#[test]
fn a_trailing_terminator_does_not_add_an_empty_line() {
    let source = chars("one\n");
    let lines = SourceLines::new(&source);
    assert_eq!(lines.starts.len(), 2);
    assert_eq!(lines.line_range(1), 4..4);
}
