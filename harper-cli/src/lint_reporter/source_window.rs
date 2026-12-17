use std::ops::Range;

use harper_core::Span;

use self::width::{char_width, drawn_width, is_line_terminator, trimmed_end};

mod width;

#[cfg(test)]
mod tests;

/// Ariadne prints a source line in full and does not wrap it, so a lint on a line wider than
/// this is rendered as a bounded window around the lint instead.
const MAX_LINE_LEN: usize = 120;

/// Leading context kept before a windowed lint, when the width budget allows it.
const LEADING_CONTEXT: usize = 24;

/// Fewest columns of source a window keeps when its message alone cannot fit any terminal.
/// Shrinking the source to nothing would hide the lint without making any row shorter, so the
/// window keeps a readable floor and the label overflows regardless.
const MIN_WINDOW: usize = 40;

/// Columns ariadne spends on the smallest arrow it can draw: the corner plus one stroke.
const MIN_ARROW: usize = 2;

/// Ariadne's tab width, in columns.
const TAB_WIDTH: usize = 4;

/// A bounded slice of a document's source that ariadne can render without wrapping.
pub struct LintWindow {
    /// Source identifier, unique within one report.
    ///
    /// This must not carry a location: ariadne appends `line:col` to whatever it is given,
    /// so embedding one here prints the location twice (`file.md:2:9:2:9`).
    pub id: String,
    /// The slice text, with `…` marking truncated edges and newlines making its line
    /// numbers absolute (see [`SourceLines::window_for_lint`]).
    pub text: String,
    /// The lint span, remapped into `text`.
    pub span: Range<usize>,
}

/// Line index over a document's source, using the same line boundaries ariadne uses: any of its
/// seven separators ends a line, and `\r\n` counts as one terminator. Splitting on `\n` alone
/// would make a CR- or form-feed-separated file look like a single line, so every lint on it
/// would be windowed and print the wrong line number.
pub struct SourceLines {
    starts: Vec<usize>,
    /// Exclusive end of each line, excluding its terminator.
    ends: Vec<usize>,
}

impl SourceLines {
    pub fn new(source: &[char]) -> Self {
        let mut starts = vec![0];
        let mut ends = Vec::new();
        let mut index = 0;
        while index < source.len() {
            if !is_line_terminator(source[index]) {
                index += 1;
                continue;
            }
            ends.push(index);
            // `\r\n` is one terminator, so the next line starts past both characters.
            if source[index] == '\r' && source.get(index + 1) == Some(&'\n') {
                index += 1;
            }
            index += 1;
            starts.push(index);
        }
        if ends.len() < starts.len() {
            ends.push(source.len());
        }
        Self { starts, ends }
    }

    /// The 0-based line containing `index`.
    fn line_of(&self, index: usize) -> usize {
        self.starts
            .partition_point(|&start| start <= index)
            .saturating_sub(1)
    }

    /// The char range of `line`, excluding its terminator.
    fn line_range(&self, line: usize) -> Range<usize> {
        self.starts[line]..self.ends[line]
    }

    /// Columns ariadne spends before a snippet's source text: a space, the line number padded to
    /// the widest in the report, a space, the margin bar, and a space.
    ///
    /// Ariadne pads to the widest line number among the lines a report's labels touch, so the
    /// document's last line number is an upper bound, never an underestimate.
    fn gutter_width(&self) -> usize {
        self.starts.len().to_string().len() + 4
    }

    /// Clamp `span` to the first line it touches.
    ///
    /// Ariadne gives every multi-line label its own margin column, so a file with many
    /// multi-line lints (long sentences, unclosed quotes, ...) produces enormous indentation
    /// even when every source line is short. Rendering the first line only keeps the label
    /// inline; the lint message still describes the full range.
    pub fn clamp_to_line(&self, source: &[char], span: &Span<char>) -> Span<char> {
        let start = span.start.min(source.len());
        let end = span.end.min(source.len()).max(start);
        let line = self.line_of(start);
        let line_range = self.line_range(line);
        Span::new(start, end.min(line_range.end).max(start))
    }

    /// Returns `None` if every line touched by `span` fits ariadne's rendering. Otherwise, returns
    /// a bounded window of the source around `span`, with the span remapped into it and truncated
    /// edges marked with `…`.
    ///
    /// The window is padded with `line` leading newlines so that ariadne prints the lint's
    /// real location: it derives the header's `line:col` and the body gutter alike from the
    /// snippet's own line index, ignoring `display_line_offset` for the gutter
    /// (`ariadne 0.6.0`, `write.rs:339`).
    ///
    /// `message_width` is the column count of the label text ariadne prints beside the span
    /// (plain text, without colour escapes).
    pub fn window_for_lint(
        &self,
        source: &[char],
        span: &Span<char>,
        identifier: &str,
        message_width: usize,
    ) -> Option<LintWindow> {
        let start = span.start.min(source.len());
        let end = span.end.min(source.len()).max(start);

        let first_line = self.line_of(start);
        let last_line = self.line_of(end.saturating_sub(1).max(start));
        let longest = (first_line..=last_line)
            .map(|line| {
                let range = self.line_range(line);
                drawn_width(source, range.start..trimmed_end(source, range))
            })
            .max()
            .unwrap_or(0);

        let margin = self.gutter_width();
        // The source row is drawn in full, less a column if a trailing `…` marks it cut. A line
        // that fits the terminal once its gutter is added is printed as it is.
        let source_room = MAX_LINE_LEN.saturating_sub(margin);
        if longest <= source_room {
            return None;
        }

        // Ariadne draws a label as `margin + arrow + ' ' + message`, the arrow running two
        // characters past the span's end. What is left after the margin and the message is room
        // for that arrow, and so for the source it points at. When even the shortest arrow cannot
        // fit, no window width can bring the label inside the terminal, so the window keeps a
        // readable floor instead of cutting the span to nothing and overflowing anyway.
        let arrow_room = match MAX_LINE_LEN.saturating_sub(margin + 1 + message_width) {
            room if room >= MIN_ARROW => room,
            _ => MIN_WINDOW,
        };

        let line_range = self.line_range(first_line);
        // Ariadne trims trailing whitespace from a source row, so nothing past this is drawn.
        let body_end = trimmed_end(source, line_range.clone());

        // Leading context is kept in columns, leaving the arrow room for the lint itself.
        let context = LEADING_CONTEXT
            .min(arrow_room.saturating_sub(3))
            .min(start - line_range.start);
        let mut leading = 0;
        let mut used = 0;
        while leading < context {
            let width = char_width(source[start - leading - 1], 0);
            if used + width > context {
                break;
            }
            used += width;
            leading += 1;
        }
        let window_start = start - leading;
        let prefix = window_start > line_range.start;
        let marker = usize::from(prefix);

        // Ariadne keys tab stops to the character index within the line it draws, so columns are
        // measured on the window's own characters. Every character adds at least one column, so
        // the scan stops once neither budget can be reached from what remains.
        let limit = (window_start + arrow_room.max(source_room) + 2)
            .min(body_end)
            .max(window_start);
        let mut columns = Vec::with_capacity(limit - window_start + 2);
        columns.push(0);
        if prefix {
            columns.push(1);
        }
        for (index, &c) in source[window_start..limit].iter().enumerate() {
            let columns_so_far = *columns.last().unwrap();
            columns.push(columns_so_far + char_width(c, index + marker));
        }
        // Characters past the end of the line still advance the arrow, one column each.
        let arrow = |chars: usize| {
            let drawn = chars.min(columns.len() - 1);
            columns[drawn] + chars - drawn
        };
        let drawn = |chars: usize| columns[chars.min(columns.len() - 1)];

        // A span wider than the arrow is cut, as `clamp_to_line` does for multi-line spans: the
        // message still describes the full range.
        let mut span_end = start;
        for index in start..=end.min(body_end) {
            if arrow(index - window_start + marker + 2) > arrow_room {
                break;
            }
            span_end = index;
        }
        let mut window_end = span_end;
        for index in span_end..=body_end {
            if drawn(index - window_start + marker) + usize::from(index < body_end) > source_room {
                break;
            }
            window_end = index;
        }
        let suffix = window_end < body_end;

        let line = self.line_of(window_start);
        let mut text = String::with_capacity(line + window_end - window_start + 2);
        text.extend(std::iter::repeat_n('\n', line));
        if prefix {
            text.push('…');
        }
        text.extend(&source[window_start..window_end]);
        if suffix {
            text.push('…');
        }

        let prefix_len = line + usize::from(prefix);
        let source_len = window_end - window_start;
        let remap = |index: usize| {
            (index.saturating_sub(window_start) + prefix_len).min(prefix_len + source_len)
        };

        Some(LintWindow {
            // Bare identifier: ariadne appends `line:col` itself, and the caller
            // disambiguates repeats with a `#n` suffix.
            id: identifier.to_owned(),
            text,
            span: remap(start)..remap(span_end),
        })
    }
}
