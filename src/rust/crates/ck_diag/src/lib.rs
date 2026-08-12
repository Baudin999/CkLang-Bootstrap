#![forbid(unsafe_code)]

//! Diagnostic types and rendering. The surface is intentionally small: a
//! [`Diagnostic`] carries a stable error code, a human-readable message, a
//! primary span, and zero or more secondary [`Label`]s — the **error bag** is
//! a plain `&[Diagnostic]`. [`render_file`] turns one file's bag into the
//! plain-text report golden tests assert against, in three stages:
//!
//! 1. **bag** — the structured diagnostics, untouched (code, message, file
//!    id, byte span stay losslessly available to machine consumers; the trap
//!    surfaces reconcile via [`line_col`], never by parsing rendered text);
//! 2. **aggregator** — each span becomes a *mark* on its source line, and
//!    marks whose context windows (the offending line ± [`CONTEXT_LINES`])
//!    overlap group into one shared **window** — a pure, unit-testable step;
//! 3. **reporter** — each window renders once: the `error[EXXXX]: message`
//!    head lines (unchanged format), an arrow line, the excerpt with a
//!    line-number gutter, and one caret line per mark keyed by its code so
//!    the reader matches message to mark.
//!
//! ```text
//! error[E0048]: expected expression
//! error[E0062]: expected `}` to close match body
//!    --> tests/corpus/calc/Calc.ck:104:4
//!     |
//! 102 |     Op::Sub(first, second) -> subtract(first, second)
//! 103 |     Op::Mul(first, second) -> multiply(first, second)
//! 104 |   };
//!     |    ^ E0048
//!     |    ^ E0062
//! 105 |
//! 106 |   let doubled: Int = double(result);
//! ```
//!
//! Rendering rules:
//! - `line:col` are 1-based; the column counts Unicode scalar values from the
//!   line start (the same rule as [`line_col`] and the `# trap` grammar).
//! - A zero-length span renders a single caret at its column.
//! - A span at end-of-file clamps to the **last real line**, pointing one
//!   past its end — never an empty excerpt, never a panic. (This clamp is the
//!   one place a rendered `line:col` can differ from the raw [`line_col`]
//!   walk, which counts the virtual line after a trailing newline.)
//! - A multi-line span underlines to the end of its first line and appends
//!   `(spans N lines)`.
//! - Marks within a file render in **source order** (the window sweep); one
//!   blank line separates windows.
//! - [`Style::Bold`] additionally wraps each marked source range and each
//!   caret line in ANSI SGR bold — for a terminal; goldens and tests always
//!   compare the [`Style::Plain`] form, which carries no escape codes.
//!
//! The file path and source text are supplied at render time by the caller
//! (a `Diagnostic` only knows its `FileId`); this crate stays dependency-light
//! and never loads files itself. The driver's path rule: relative to the
//! current working directory when the file lies beneath it, otherwise as
//! resolved (see `docs/impl/08-diagnostics.md`).

use ck_span::Span;
use std::fmt::Write as _;

/// Context lines shown above and below a marked line in its window.
const CONTEXT_LINES: usize = 2;

const BOLD: &str = "\u{1b}[1m";
const RESET: &str = "\u{1b}[0m";

/// Severity of a diagnostic. Slice 1 has only `Error`; `Warning` and `Note`
/// land when the resolver/type-checker need them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Severity {
    Error,
}

/// How [`render_file`] decorates its output. `Plain` is the deterministic,
/// escape-free form every golden and test compares; `Bold` adds ANSI SGR bold
/// around marked source ranges and caret lines for a terminal (the driver
/// selects it only when stderr is a tty and `NO_COLOR` is unset).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Plain,
    Bold,
}

/// A secondary labelled span attached to a diagnostic — e.g. "first declared
/// here" pointing at an earlier declaration that a duplicate collides with.
/// The primary span lives on [`Diagnostic::span`]; labels render as `note`
/// marks beneath their error's head line.
///
/// A label's span is assumed to share the primary span's file: the resolver
/// only attaches same-module labels (E0304's two locations are one module's
/// header or impl), and `render_file` is given a single file path. Cross-file
/// labels wait for the richer rendering tracked in `08-diagnostics.md`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    pub span: Span,
    pub message: String,
}

/// A diagnostic the user (or AI) needs to see.
///
/// `code` is a stable identifier (e.g. `"E0001"`) — part of the public
/// surface, golden-tested. `message` is the one-line summary. `span` points
/// at the offending source region. `labels` carries secondary spans (empty
/// for a single-span diagnostic). The file path and source text are supplied
/// at render time by the harness because a `Diagnostic` only knows its
/// `FileId`, not the VFS that resolves it back to a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: &'static str,
    pub message: String,
    pub span: Span,
    pub labels: Vec<Label>,
}

impl Diagnostic {
    #[must_use]
    pub fn error(code: &'static str, message: impl Into<String>, span: Span) -> Self {
        Self {
            severity: Severity::Error,
            code,
            message: message.into(),
            span,
            labels: Vec::new(),
        }
    }

    /// Attach a secondary labelled span (e.g. "first declared here"). Chains:
    /// `Diagnostic::error(...).with_label(other_span, "...")`.
    #[must_use]
    pub fn with_label(mut self, span: Span, message: impl Into<String>) -> Self {
        self.labels.push(Label {
            span,
            message: message.into(),
        });
        self
    }
}

/// 1-based `(line, col)` of byte offset `byte` within `src`; the column counts
/// Unicode scalar values from the line start. A `byte` at or past the end of
/// `src` clamps to the final position — the location an EOF diagnostic
/// carries. This is the raw walk the `# trap` / `trap.md` surfaces reconcile
/// with ([`render_file`]'s excerpt additionally clamps EOF to the last real
/// line).
#[must_use]
pub fn line_col(src: &str, byte: u32) -> (u32, u32) {
    let byte = byte as usize;
    let mut line = 1u32;
    let mut col = 1u32;
    for (i, ch) in src.char_indices() {
        if i >= byte {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

/// Render one file's diagnostics as grouped, deterministic plain-text windows
/// (see the crate docs for the pipeline and the exact shape). Marks render in
/// source order; windows are separated by one blank line; the output ends
/// with a single `\n` (or is empty for an empty bag).
///
/// `file` is the human-facing path of the diagnostics' source file and `src`
/// is that file's full text (every span indexes into it), both supplied by
/// the caller because a diagnostic carries only a `FileId`.
#[must_use]
pub fn render_file(diags: &[Diagnostic], file: &str, src: &str, style: Style) -> String {
    let lines = line_table(src);
    let marks = collect_marks(diags, src, &lines);
    let windows = group_windows(&marks, lines.len());
    let mut out = String::new();
    for window in &windows {
        if !out.is_empty() {
            out.push('\n');
        }
        push_heads(&mut out, window, &marks, diags);
        push_excerpt(&mut out, window, &marks, diags, file, &lines, style);
    }
    out
}

/// Line table: `(byte offset of line start, text without the newline)` per
/// source line. A file that ends with `\n` gets **no** virtual final line (an
/// EOF span clamps to the last real line); an empty file is one empty line.
fn line_table(src: &str) -> Vec<(usize, &str)> {
    let mut lines: Vec<(usize, &str)> = Vec::new();
    let mut offset = 0;
    for piece in src.split_inclusive('\n') {
        lines.push((offset, piece.strip_suffix('\n').unwrap_or(piece)));
        offset += piece.len();
    }
    if lines.is_empty() {
        lines.push((0, ""));
    }
    lines
}

/// One span resolved against the line table: which source line it marks (a
/// 0-based index), the 1-based caret column, the caret run and bold run
/// lengths (chars; the caret run is min 1, the bold run is 0 for a
/// zero-length span), how many lines the span covers, which diagnostic it
/// belongs to, and whether it is that diagnostic's primary span (`label` is
/// `None`) or one of its labels (`Some(index)`).
struct Mark {
    line: usize,
    col: usize,
    caret_len: usize,
    bold_len: usize,
    spanned_lines: usize,
    diag: usize,
    label: Option<usize>,
}

impl Mark {
    /// The short key printed after the caret run, matching the mark to its
    /// head line: the error code for a primary, `note` for a label.
    fn key<'a>(&self, diags: &'a [Diagnostic]) -> &'a str {
        match self.label {
            None => diags[self.diag].code,
            Some(_) => "note",
        }
    }
}

/// Resolve every diagnostic's primary and label spans to [`Mark`]s, sorted to
/// source order (line, then column; ties keep bag order — the stable sort).
fn collect_marks(diags: &[Diagnostic], src: &str, lines: &[(usize, &str)]) -> Vec<Mark> {
    let mut marks = Vec::new();
    for (i, diag) in diags.iter().enumerate() {
        marks.push(resolve_mark(diag.span, src, lines, i, None));
        for (j, label) in diag.labels.iter().enumerate() {
            marks.push(resolve_mark(label.span, src, lines, i, Some(j)));
        }
    }
    marks.sort_by_key(|m| (m.line, m.col));
    marks
}

/// The largest UTF-8 char boundary at or below `byte` (which must be within
/// `s`). Already-valid offsets are returned unchanged, so this only ever moves
/// an offset that would otherwise panic a slice.
fn floor_boundary(s: &str, byte: usize) -> usize {
    let mut b = byte.min(s.len());
    while b > 0 && !s.is_char_boundary(b) {
        b -= 1;
    }
    b
}

/// Resolve one span to its [`Mark`]. Positions at or past the end of the file
/// clamp to the last real line, one past its end — a trailing newline never
/// yields an empty virtual line as the excerpt.
fn resolve_mark(
    span: Span,
    src: &str,
    lines: &[(usize, &str)],
    diag: usize,
    label: Option<usize>,
) -> Mark {
    // Every offset is floored to a UTF-8 char boundary before it indexes a
    // `str`. A span is a byte range and nothing upstream guarantees it lands on
    // a boundary; a span that splits a multi-byte char (a `═` in a comment
    // banner is the one that caught this) must render a slightly wide caret,
    // never panic. The renderer is the last thing standing between a real
    // diagnostic and the user — if it crashes, a type error is reported as a
    // compiler bug.
    let start = floor_boundary(src, span.start.to_usize().min(src.len()));
    let end = floor_boundary(src, span.end.to_usize().clamp(start, src.len()));
    let line = lines.partition_point(|&(o, _)| o <= start) - 1;
    let (line_start, text) = lines[line];
    // Clamp an in-line byte offset to the line's text (a span touching the
    // `\n`, or sitting at EOF, points one past the line's last char).
    let in_line = |byte: usize| floor_boundary(text, (byte - line_start).min(text.len()));
    let col = text[..in_line(start)].chars().count() + 1;
    let bold_len = text[in_line(start)..in_line(end)].chars().count();
    Mark {
        line,
        col,
        caret_len: bold_len.max(1),
        bold_len,
        spanned_lines: src[start..end].matches('\n').count() + 1,
        diag,
        label,
    }
}

/// One rendered window: an inclusive range of 0-based source lines and the
/// indices (into the sorted mark list) of the marks it shows.
struct Window {
    first: usize,
    last: usize,
    marks: Vec<usize>,
}

/// The **aggregator**: sweep the source-ordered marks, give each a context
/// window of ± [`CONTEXT_LINES`] around its line, and merge marks whose
/// windows overlap or touch into one shared window. Pure — no I/O, no
/// rendering — so grouping is testable on its own.
fn group_windows(marks: &[Mark], line_count: usize) -> Vec<Window> {
    let mut windows: Vec<Window> = Vec::new();
    for (i, mark) in marks.iter().enumerate() {
        let first = mark.line.saturating_sub(CONTEXT_LINES);
        let last = (mark.line + CONTEXT_LINES).min(line_count - 1);
        match windows.last_mut() {
            Some(w) if first <= w.last + 1 => {
                w.last = w.last.max(last);
                w.marks.push(i);
            }
            _ => windows.push(Window {
                first,
                last,
                marks: vec![i],
            }),
        }
    }
    windows
}

/// Append a window's head lines: for each primary mark (in source order) the
/// unchanged `error[EXXXX]: message` line followed by its labels as indented
/// `  note:` lines; a label whose primary sits in another window heads this
/// one with an unindented `note:` line instead, so its message still appears
/// beside its excerpt.
fn push_heads(out: &mut String, window: &Window, marks: &[Mark], diags: &[Diagnostic]) {
    let has_primary_of = |diag: usize| {
        window
            .marks
            .iter()
            .any(|&m| marks[m].diag == diag && marks[m].label.is_none())
    };
    for &m in &window.marks {
        let mark = &marks[m];
        let diag = &diags[mark.diag];
        match mark.label {
            None => {
                let sev = match diag.severity {
                    Severity::Error => "error",
                };
                let _ = writeln!(
                    out,
                    "{sev}[{code}]: {msg}",
                    code = diag.code,
                    msg = diag.message
                );
                for label in &diag.labels {
                    let _ = writeln!(out, "  note: {msg}", msg = label.message);
                }
            }
            Some(j) if !has_primary_of(mark.diag) => {
                let _ = writeln!(out, "note: {msg}", msg = diag.labels[j].message);
            }
            Some(_) => {} // its message already sits under the error head above
        }
    }
}

/// Append a window's excerpt: the arrow line (anchored at the first primary
/// mark, or the first mark), a gutter bar, then each source line of the
/// window followed by one caret line per mark on it. No line carries trailing
/// whitespace.
fn push_excerpt(
    out: &mut String,
    window: &Window,
    marks: &[Mark],
    diags: &[Diagnostic],
    file: &str,
    lines: &[(usize, &str)],
    style: Style,
) {
    let width = (window.last + 1).to_string().len();
    let pad = " ".repeat(width);
    let anchor = window
        .marks
        .iter()
        .find(|&&m| marks[m].label.is_none())
        .or_else(|| window.marks.first())
        .map(|&m| &marks[m])
        .expect("a window always holds at least one mark");
    let _ = writeln!(
        out,
        "{pad}--> {file}:{line}:{col}",
        line = anchor.line + 1,
        col = anchor.col,
    );
    let _ = writeln!(out, "{pad} |");
    for (line, &(_, text)) in lines
        .iter()
        .enumerate()
        .take(window.last + 1)
        .skip(window.first)
    {
        let on_line: Vec<&Mark> = window
            .marks
            .iter()
            .map(|&m| &marks[m])
            .filter(|m| m.line == line)
            .collect();
        push_source_line(out, line, text, &on_line, width, style);
        for mark in on_line {
            push_caret_line(out, mark, diags, &pad, style);
        }
    }
}

/// Append one numbered source line, bolding each marked range under
/// [`Style::Bold`]. An empty line renders as the bare gutter (no trailing
/// space).
fn push_source_line(
    out: &mut String,
    line: usize,
    text: &str,
    on_line: &[&Mark],
    width: usize,
    style: Style,
) {
    let _ = write!(out, "{line_no:>width$} |", line_no = line + 1);
    if text.is_empty() {
        out.push('\n');
        return;
    }
    out.push(' ');
    match style {
        Style::Plain => out.push_str(text),
        Style::Bold => {
            let ranges: Vec<(usize, usize)> = on_line
                .iter()
                .filter(|m| m.bold_len > 0)
                .map(|m| (m.col - 1, m.col - 1 + m.bold_len))
                .collect();
            out.push_str(&bold_ranges(text, &ranges));
        }
    }
    out.push('\n');
}

/// Append one mark's caret line: gutter bar, leading spaces to the mark's
/// column, the caret run, its key (code or `note`), and — for a multi-line
/// span — the `(spans N lines)` extent. Bold wraps the carets and key under
/// [`Style::Bold`].
fn push_caret_line(out: &mut String, mark: &Mark, diags: &[Diagnostic], pad: &str, style: Style) {
    let lead = " ".repeat(mark.col - 1);
    let carets = "^".repeat(mark.caret_len);
    let key = mark.key(diags);
    let extent = if mark.spanned_lines > 1 {
        format!(" (spans {} lines)", mark.spanned_lines)
    } else {
        String::new()
    };
    let line = match style {
        Style::Plain => format!("{carets} {key}{extent}"),
        Style::Bold => format!("{BOLD}{carets} {key}{extent}{RESET}"),
    };
    let _ = writeln!(out, "{pad} | {lead}{line}");
}

/// Wrap each of the given (already source-ordered, possibly overlapping)
/// char ranges of `text` in ANSI bold, merging overlaps so escapes never
/// nest.
fn bold_ranges(text: &str, ranges: &[(usize, usize)]) -> String {
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for &(start, end) in ranges {
        match merged.last_mut() {
            Some(m) if start <= m.1 => m.1 = m.1.max(end),
            _ => merged.push((start, end)),
        }
    }
    let mut out = String::new();
    let mut next = merged.iter().peekable();
    let mut open = false;
    for (i, ch) in text.chars().enumerate() {
        if let Some(&&(start, end)) = next.peek() {
            if i == start {
                out.push_str(BOLD);
                open = true;
            }
            if i == end {
                out.push_str(RESET);
                open = false;
                next.next();
                // A following range may start on this same char.
                if let Some(&&(s, _)) = next.peek()
                    && s == i
                {
                    out.push_str(BOLD);
                    open = true;
                }
            }
        }
        out.push(ch);
    }
    if open {
        out.push_str(RESET);
    }
    out
}

#[cfg(test)]
mod tests;
