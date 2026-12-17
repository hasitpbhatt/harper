use std::io::Write;
use std::process::Command;

fn harper_cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_harper-cli"))
}

/// Terminal columns of `line`: ANSI escapes take none, a tab advances to the next tab stop
/// (as ariadne renders it), and wide characters take two.
fn columns(line: &str) -> usize {
    let mut columns = 0;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => {
                for escape in chars.by_ref() {
                    if escape == 'm' {
                        break;
                    }
                }
            }
            '\t' => columns += 4 - columns % 4,
            c if is_wide(c) => columns += 2,
            _ => columns += 1,
        }
    }
    columns
}

/// Whether a character occupies two terminal cells (CJK and friends).
fn is_wide(c: char) -> bool {
    matches!(c as u32,
        0x1100..=0x115F | 0x2E80..=0x303E | 0x3041..=0x33FF | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF | 0xA000..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF
        | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x1F300..=0x1FAFF
        | 0x20000..=0x3FFFD)
}

fn widest(output: &str) -> usize {
    output.lines().map(columns).max().unwrap_or(0)
}

/// Lint a committed fixture and return the rendered advice.
fn advice_for(fixture: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(fixture);
    let output = harper_cli()
        .args(["--no-color", "lint", path.to_str().unwrap()])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(stdout.contains("Advice:"), "missing advice:\n{stdout}");
    stdout
}

/// A scraped transcript is one enormous line per paragraph, so every lint on it is windowed.
/// Ariadne anchors the message at the span's end column, which used to push the label far to
/// the right of an already-wide window.
#[test]
fn transcript_advice_fits_a_standard_terminal() {
    let stdout = advice_for("transcript.txt");
    let widest = widest(&stdout);
    assert!(
        widest <= 120,
        "widest line is {widest} columns, want <= 120:\n{stdout}"
    );
}

/// The window must still show the lint's own text, so a reader can see what is wrong.
#[test]
fn windowed_advice_keeps_the_linted_text() {
    let stdout = advice_for("transcript.txt");
    for word in ["recieve", "beleive"] {
        assert!(stdout.contains(word), "window dropped {word:?}:\n{stdout}");
    }
}

/// A tab renders to the next tab stop but counts as one character, so a width bound measured
/// in chars can be breached by the renderer.
#[test]
fn tabbed_transcript_advice_fits_a_standard_terminal() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tabbed.md");
    writeln!(
        std::fs::File::create(&path).unwrap(),
        "so\tum yeah I was like you know talking to my favourite neighbour about the colour \
         of the theatre and he said it was definately a wierd shade of grey that he had never \
         seen before in his life"
    )
    .unwrap();

    let output = harper_cli()
        .args(["--no-color", "lint", path.to_str().unwrap()])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);

    let widest = widest(&stdout);
    assert!(
        widest <= 120,
        "widest line is {widest} columns, want <= 120:\n{stdout}"
    );
}

/// Colour escapes are invisible, so they must not count toward the width budget: coloured
/// output has to be exactly as wide as uncoloured output.
#[test]
fn coloured_output_matches_uncoloured_width() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/transcript.txt");
    let path = path.to_str().unwrap();

    let coloured = harper_cli().args(["lint", path]).output().unwrap();
    let coloured = String::from_utf8_lossy(&coloured.stdout);
    let plain = advice_for("transcript.txt");

    assert!(
        coloured.contains('\u{1b}'),
        "expected ANSI colour:\n{coloured}"
    );
    assert_eq!(
        widest(&coloured),
        widest(&plain),
        "colour changed the rendered width"
    );
    assert!(
        widest(&coloured) <= 120,
        "coloured output is {} columns:\n{coloured}",
        widest(&coloured)
    );
}

/// Lint a file written to a temporary directory and return the rendered advice.
fn advice_for_source(name: &str, source: &str) -> String {
    advice_for_source_with(name, source, &[])
}

fn advice_for_source_with(name: &str, source: &str, extra: &[&str]) -> String {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, source).unwrap();
    let output = harper_cli()
        .args(["--no-color", "lint"])
        .args(extra)
        .arg(path.to_str().unwrap())
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// Tabs before a lint take a tab stop each, but used to be budgeted as one character each, so a
/// run of tabs in the leading context pushed the label past the terminal.
#[test]
fn tabbed_leading_context_fits_a_standard_terminal() {
    let stdout = advice_for_source_with(
        "tabs.md",
        &format!(
            "{}\t\t\t\t\t\t\t\t\t\t\t\t\t\t\t\t\t\t\t\t\t\t\t\t an test {}\n",
            "word ".repeat(80),
            "tail ".repeat(20)
        ),
        &["--only", "AnA"],
    );
    let widest = widest(&stdout);
    assert!(
        widest <= 120,
        "widest line is {widest} columns, want <= 120:\n{stdout}"
    );
}

/// Wide characters take two cells, so a leading context measured in characters undercounts
/// them and the label lands past the terminal.
#[test]
fn wide_characters_fit_a_standard_terminal() {
    let stdout = advice_for_source("wide.md", &format!("{} recieve\n", "漢字".repeat(100)));
    let widest = widest(&stdout);
    assert!(
        widest <= 120,
        "widest line is {widest} columns, want <= 120:\n{stdout}"
    );
}

/// Ariadne ends a line at a carriage return too. Indexing only `\n` made a CR-separated file look
/// like one line, so every lint was windowed and the headers printed the wrong line number.
#[test]
fn carriage_returns_keep_window_headers_accurate() {
    let long_line = "so um yeah I was like you know talking to my favourite neighbour about the \
                     colour of the theatre and he said it was definately a wierd shade of grey";
    let source = format!("{}{long_line}\r", "This is an test.\r".repeat(4));
    let stdout = advice_for_source("cr.md", &source);

    // The long line is the fifth one, and ariadne numbers lines by every separator it splits on.
    assert!(
        stdout.contains("cr.md#") && stdout.contains(":5:"),
        "windowed snippets should be on line 5:\n{stdout}"
    );
    let widest = widest(&stdout);
    assert!(
        widest <= 120,
        "widest line is {widest} columns, want <= 120:\n{stdout}"
    );
}

/// The windowing threshold compares the source against the terminal *minus the gutter*: a line
/// that fits the terminal on its own still overflows once its line number is drawn.
#[test]
fn a_line_as_wide_as_the_terminal_is_windowed() {
    // 118 columns of source, so the 5-column gutter would push the row to 123.
    let line = format!("{} an test\n", "word ".repeat(22));
    assert_eq!(line.trim_end().chars().count(), 118);
    let stdout = advice_for_source("edge.md", &line);
    let widest = widest(&stdout);
    assert!(
        widest <= 120,
        "widest line is {widest} columns, want <= 120:\n{stdout}"
    );
}
