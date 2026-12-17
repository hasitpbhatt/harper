//! Width model for the advice snippet: the columns ariadne draws for a line.

use std::ops::Range;

use unicode_width::UnicodeWidthChar;

use super::TAB_WIDTH;

/// Whether `c` ends a line, matching ariadne's `Source` split (`source.rs`): all seven of its
/// separators, with `\r\n` handled as a single terminator by the caller.
pub(super) fn is_line_terminator(c: char) -> bool {
    matches!(
        c,
        '\r' | '\n' | '\x0B' | '\x0C' | '\u{0085}' | '\u{2028}' | '\u{2029}'
    )
}

/// Columns one character occupies when ariadne draws it at index `col` of its line: a tab
/// advances to the next tab stop, other whitespace takes one column, and the rest use their
/// terminal display width.
pub(super) fn char_width(c: char, col: usize) -> usize {
    match c {
        '\t' => TAB_WIDTH - col % TAB_WIDTH,
        c if c.is_whitespace() => 1,
        c => c.width().unwrap_or(1),
    }
}

/// The end of `range` with trailing whitespace removed, as ariadne trims a source row before
/// drawing it. `range.end` itself when the row is entirely whitespace.
pub(super) fn trimmed_end(source: &[char], range: Range<usize>) -> usize {
    (range.start..range.end)
        .rev()
        .find(|&index| !source[index].is_whitespace())
        .map_or(range.end, |index| index + 1)
}

/// Columns ariadne draws for `range`, as a prefix of the line that starts at index 0.
pub(super) fn drawn_width(source: &[char], range: Range<usize>) -> usize {
    source[range]
        .iter()
        .enumerate()
        .map(|(col, &c)| char_width(c, col))
        .sum()
}
