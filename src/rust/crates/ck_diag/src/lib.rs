#![forbid(unsafe_code)]

//! Diagnostic types and rendering. The surface is intentionally small: a
//! `Diagnostic` carries a stable error code, a human-readable message, a
//! primary span, and zero or more secondary [`Label`]s. `render` formats one
//! diagnostic into the byte-stable representation that golden tests assert
//! against.
//!
//! Secondary labels — additional spans with their own message (e.g. "first
//! declared here") — landed in slice N1 for the duplicate-declaration error
//! E0304, which must name both the duplicate and the original location. Each
//! label renders as an indented `note:` line beneath the primary. Source-line
//! excerpts, caret underlines, and "did you mean" suggestions remain slice-2+
//! work tracked in `docs/impl/08-diagnostics.md`.

use ck_span::Span;
use std::fmt::Write as _;

/// Severity of a diagnostic. Slice 1 has only `Error`; `Warning` and `Note`
/// land when the resolver/type-checker need them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Severity {
    Error,
}

/// A secondary labelled span attached to a diagnostic — e.g. "first declared
/// here" pointing at an earlier declaration that a duplicate collides with.
/// The primary span lives on [`Diagnostic::span`]; labels render beneath it.
///
/// A label's span is assumed to share the primary span's file: the resolver
/// only attaches same-module labels (E0304's two locations are one module's
/// header or impl), and `render` is given a single file path. Cross-file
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
/// for a single-span diagnostic). The file path is supplied at render time
/// by the harness because a `Diagnostic` only knows its `FileId`, not the
/// VFS that resolves it back to a name.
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

/// Render one diagnostic into a deterministic single-line form.
///
/// `file` is the human-facing path of the diagnostic's source file
/// (e.g. `/src/main.ck`), supplied by the caller because the diagnostic
/// carries only a `FileId`. The format is byte-stable; goldens under
/// `tests/**/*.cktest` assert it exactly.
#[must_use]
pub fn render(diag: &Diagnostic, file: &str) -> String {
    let sev = match diag.severity {
        Severity::Error => "error",
    };
    let mut out = String::new();
    // Writing to a `String` is infallible; the `Result` is dropped intentionally.
    let _ = writeln!(
        out,
        "{sev}[{code}]: {message} [file={file} bytes={start}..{end}]",
        sev = sev,
        code = diag.code,
        message = diag.message,
        file = file,
        start = diag.span.start.0,
        end = diag.span.end.0,
    );
    for label in &diag.labels {
        let _ = writeln!(
            out,
            "  note: {message} [file={file} bytes={start}..{end}]",
            message = label.message,
            file = file,
            start = label.span.start.0,
            end = label.span.end.0,
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ck_span::{BytePos, FileId};

    #[test]
    fn render_error_format_is_stable() {
        let span = Span::new(FileId(0), BytePos(0), BytePos(1));
        let diag = Diagnostic::error("E0001", "unrecognized character `@`", span);
        let rendered = render(&diag, "/src/main.ck");
        assert_eq!(
            rendered,
            "error[E0001]: unrecognized character `@` [file=/src/main.ck bytes=0..1]\n"
        );
    }

    #[test]
    fn render_with_secondary_label_emits_note_line() {
        let dup = Span::new(FileId(0), BytePos(20), BytePos(25));
        let original = Span::new(FileId(0), BytePos(0), BytePos(5));
        let diag = Diagnostic::error("E0304", "duplicate top-level declaration `Order`", dup)
            .with_label(original, "`Order` first declared here as a type");
        let rendered = render(&diag, "/src/M.ck");
        assert_eq!(
            rendered,
            concat!(
                "error[E0304]: duplicate top-level declaration `Order` \
                 [file=/src/M.ck bytes=20..25]\n",
                "  note: `Order` first declared here as a type \
                 [file=/src/M.ck bytes=0..5]\n",
            )
        );
    }
}
