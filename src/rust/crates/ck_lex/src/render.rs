//! The deterministic token renderer for `.cktest` / snapshot goldens. Split
//! out of `lib.rs` to hold that file under its R3 cap; the format is byte-stable
//! contract (`ck_cktest::render` concatenates it under `# expected: tokens`).

use crate::LexOutput;

/// Render a lex output deterministically for snapshot / `.cktest` goldens.
///
/// One line per token. Format: `  [<start>..<end>]   <Kind:14>` followed by
/// the source slice in Rust debug-string form (`"foo"`, `" "`, `"\n"`) for
/// non-empty spans. Eof and other zero-width tokens omit the text excerpt.
/// Output is byte-stable; consumers (notably `ck_cktest::render`) build
/// `# expected: tokens` sections by concatenating this against per-page
/// headers.
#[must_use]
pub fn render_tokens(out: &LexOutput, src: &str) -> String {
    use std::fmt::Write as _;
    let mut buf = String::new();
    for token in &out.tokens {
        // Pad the Kind column to width 14 only when a text excerpt follows;
        // padding before EOL would leave trailing whitespace that editors
        // strip and `.cktest` goldens would break on.
        let _ = write!(buf, "  [{}..{}]   ", token.span.start.0, token.span.end.0);
        let kind = format!("{:?}", token.kind);
        if token.span.is_empty() {
            let _ = writeln!(buf, "{kind}");
        } else {
            let start = token.span.start.to_usize();
            let end = token.span.end.to_usize();
            let excerpt = &src[start..end];
            let _ = writeln!(buf, "{kind:<14}{excerpt:?}");
        }
    }
    buf
}
