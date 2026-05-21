#![forbid(unsafe_code)]

//! Diagnostic types and rendering. Slice 1 keeps the surface intentionally
//! small: a `Diagnostic` carries a stable error code, a human-readable
//! message, and a span. `render` formats one diagnostic into the byte-stable
//! representation that golden tests assert against.
//!
//! Source-line excerpts, "did you mean" suggestions, and multi-label
//! diagnostics are slice-2+ work tracked in `docs/impl/08-diagnostics.md`.

use ck_span::Span;
use std::fmt::Write as _;

/// Severity of a diagnostic. Slice 1 has only `Error`; `Warning` and `Note`
/// land when the resolver/type-checker need them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Severity {
    Error,
}

/// A diagnostic the user (or AI) needs to see.
///
/// `code` is a stable identifier (e.g. `"E0001"`) — part of the public
/// surface, golden-tested. `message` is the one-line summary. `span` points
/// at the offending source region.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: &'static str,
    pub message: String,
    pub span: Span,
}

impl Diagnostic {
    #[must_use]
    pub fn error(code: &'static str, message: impl Into<String>, span: Span) -> Self {
        Self {
            severity: Severity::Error,
            code,
            message: message.into(),
            span,
        }
    }
}

/// Render one diagnostic into a deterministic single-line form.
///
/// The format is byte-stable: golden tests assert this exact output. Any
/// change here must be reflected in every fixture under `tests/diag/`.
#[must_use]
pub fn render(diag: &Diagnostic) -> String {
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
        file = diag.span.file.0,
        start = diag.span.start.0,
        end = diag.span.end.0,
    );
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
        let rendered = render(&diag);
        assert_eq!(
            rendered,
            "error[E0001]: unrecognized character `@` [file=0 bytes=0..1]\n"
        );
    }
}
