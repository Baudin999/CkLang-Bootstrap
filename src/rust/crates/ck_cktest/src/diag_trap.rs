//! The `# trap` block: hand-authored diagnostic expectations.
//!
//! A fixture declares the diagnostics it intends to provoke by **code +
//! location** (`E0015: 5, 1`) rather than asserting a blessed byte-snapshot, so
//! it survives unrelated span churn and reads as authored intent. This is the
//! v0 **interim** of the locked `Testing::trap<Diagnostic>` model
//! (`docs/impl/runtime-testing/T2-diagnostic-traps-and-migration.md`); the two
//! surfaces coexist until T1/T2 land, after which `# trap` migrates to a
//! `Testing::trap<Diagnostic>` call inside a `# tests` block.
//!
//! Reconciliation is **strict-exhaustive** (the locked policy): a clean pass
//! requires every declared trap to be claimed by a distinct actual diagnostic
//! *and* no actual diagnostic to remain unclaimed — order-independent multiset
//! equality, mirroring the runtime trap engine's [`crate::Reconciliation`].

use std::fmt;

use crate::ParseError;

/// One diagnostic expectation: a stable `code` at a 1-based `line`/`col`
/// (the column counted in Unicode scalar values from the line start). The same
/// struct represents both a declared expectation (parsed from `# trap`) and an
/// actual diagnostic (lowered by [`crate::render`]).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TrapLine {
    pub code: String,
    pub line: u32,
    pub col: u32,
}

impl fmt::Display for TrapLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}, {}", self.code, self.line, self.col)
    }
}

/// Parse one `# trap` line — `E####: line, col` — into a [`TrapLine`]. Line and
/// column are 1-based; the column is a Unicode-scalar offset matching
/// [`crate::render`]'s rendering of a diagnostic's primary-span start.
pub(crate) fn parse_trap_line(raw: &str, lineno: usize) -> Result<TrapLine, ParseError> {
    fn bad(lineno: usize, message: String) -> ParseError {
        ParseError {
            line: lineno,
            message,
        }
    }
    let (code, loc) = raw.split_once(':').ok_or_else(|| {
        bad(
            lineno,
            format!("`# trap` line must be `E####: line, col`, got `{raw}`"),
        )
    })?;
    let code = code.trim();
    let well_formed =
        code.len() >= 2 && code.starts_with('E') && code[1..].bytes().all(|b| b.is_ascii_digit());
    if !well_formed {
        return Err(bad(
            lineno,
            format!("`# trap` code must look like `E0015`, got `{code}`"),
        ));
    }
    let (line_s, col_s) = loc.split_once(',').ok_or_else(|| {
        bad(
            lineno,
            format!(
                "`# trap` location must be `line, col`, got `{}`",
                loc.trim()
            ),
        )
    })?;
    let line = line_s.trim().parse::<u32>().map_err(|_| {
        bad(
            lineno,
            format!(
                "`# trap` line must be a positive integer, got `{}`",
                line_s.trim()
            ),
        )
    })?;
    let col = col_s.trim().parse::<u32>().map_err(|_| {
        bad(
            lineno,
            format!(
                "`# trap` col must be a positive integer, got `{}`",
                col_s.trim()
            ),
        )
    })?;
    if line == 0 || col == 0 {
        return Err(bad(
            lineno,
            "`# trap` line/col are 1-based and must be > 0".to_string(),
        ));
    }
    Ok(TrapLine {
        code: code.to_string(),
        line,
        col,
    })
}

/// Parse the body of a corpus `trap.md` ```` ```trap ```` block — one
/// `E####: line, col` per non-blank line — into the declared [`TrapLine`]s.
/// Shares the exact line grammar with the `.cktest` `# trap` block via
/// [`parse_trap_line`], so a corpus trap and a fixture trap read identically.
///
/// # Errors
/// Returns a [`ParseError`] on the first malformed line (the line number is
/// 1-based within `body`).
pub fn parse_trap_lines(body: &str) -> Result<Vec<TrapLine>, ParseError> {
    let mut out = Vec::new();
    for (i, raw) in body.lines().enumerate() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        out.push(parse_trap_line(trimmed, i + 1)?);
    }
    Ok(out)
}

/// 1-based `(line, col)` of byte offset `byte` within `src`; the column counts
/// Unicode scalar values from the line start. A `byte` at or past the end of
/// `src` clamps to the final position — the location an EOF diagnostic carries.
pub(crate) fn line_col(src: &str, byte: u32) -> (u32, u32) {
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

/// Outcome of reconciling a fixture's `# trap` block against its actual
/// diagnostics. A clean pass (see [`Self::is_clean`]) is multiset equality.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TrapReconciliation {
    /// Declared `# trap` lines that no actual diagnostic matched.
    pub unfired: Vec<TrapLine>,
    /// Actual diagnostics that no declared `# trap` line claimed.
    pub untrapped: Vec<TrapLine>,
}

impl TrapReconciliation {
    /// True iff every declared trap fired and no diagnostic went untrapped.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.unfired.is_empty() && self.untrapped.is_empty()
    }
}

/// Reconcile a fixture's declared `# trap` lines against the diagnostics the
/// compiler actually emitted ([`crate::RenderedSections::actual_traps`]). Each
/// declared trap consumes one matching actual diagnostic; duplicates are
/// matched one-for-one. See [`TrapReconciliation`] for the strict-exhaustive
/// policy.
#[must_use]
pub fn reconcile_diagnostic_traps(
    declared: &[TrapLine],
    actual: &[TrapLine],
) -> TrapReconciliation {
    let mut remaining: Vec<Option<&TrapLine>> = actual.iter().map(Some).collect();
    let mut unfired = Vec::new();
    for want in declared {
        match remaining
            .iter_mut()
            .find(|slot| matches!(slot, Some(a) if *a == want))
        {
            Some(slot) => *slot = None,
            None => unfired.push(want.clone()),
        }
    }
    let untrapped = remaining.into_iter().flatten().cloned().collect();
    TrapReconciliation { unfired, untrapped }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parse, render, render_blessed};

    #[test]
    fn line_col_counts_lines_and_columns_1_based() {
        assert_eq!(line_col("abc\ndef", 5), (2, 2)); // the 'e'
        assert_eq!(line_col("abc\ndef", 0), (1, 1)); // the 'a'
    }

    #[test]
    fn line_col_clamps_past_end_to_final_position() {
        assert_eq!(line_col("abc", 100), (1, 4)); // one past the last char
        assert_eq!(line_col("a\nb\n", 4), (3, 1)); // EOF after a trailing newline
    }

    #[test]
    fn parse_trap_block_into_lines() {
        let src = "# page: /a.ck\n\nx\n\n# trap\n\nE0015: 5, 1\nE0009: 1, 1\n";
        let test = parse(src).unwrap();
        assert_eq!(
            test.traps,
            vec![
                TrapLine {
                    code: "E0015".into(),
                    line: 5,
                    col: 1
                },
                TrapLine {
                    code: "E0009".into(),
                    line: 1,
                    col: 1
                },
            ]
        );
    }

    #[test]
    fn parse_rejects_malformed_trap_lines() {
        for (src, needle) in [
            ("# page: /a.ck\n\nx\n\n# trap\n\nE0015 5 1\n", "E####"),
            ("# page: /a.ck\n\nx\n\n# trap\n\nX: 1, 2\n", "E0015"),
            ("# page: /a.ck\n\nx\n\n# trap\n\nE0015: a, 2\n", "line"),
            ("# page: /a.ck\n\nx\n\n# trap\n\nE0015: 1\n", "line, col"),
            ("# page: /a.ck\n\nx\n\n# trap\n\nE0015: 0, 2\n", "1-based"),
        ] {
            let err = parse(src).unwrap_err();
            assert!(
                err.message.contains(needle),
                "src {src:?}: message {:?} lacked {needle:?}",
                err.message
            );
        }
    }

    #[test]
    fn parse_rejects_duplicate_trap_block() {
        let src = "# page: /a.ck\n\nx\n\n# trap\n\nE0001: 1, 1\n\n# trap\n\nE0002: 1, 1\n";
        let err = parse(src).unwrap_err();
        assert!(err.message.contains("duplicate"));
    }

    #[test]
    fn render_lowers_diagnostics_to_actual_traps() {
        // `@` at byte 0 is E0001 (lex) at line 1 col 1; the missing header
        // also yields E0009. Both surface as actual traps.
        let sections = render(&parse("# page: /src/main.ck\n\n@\n").unwrap());
        assert!(sections.actual_traps.contains(&TrapLine {
            code: "E0001".into(),
            line: 1,
            col: 1
        }));
        assert!(sections.actual_traps.iter().any(|t| t.code == "E0009"));
    }

    #[test]
    fn reconcile_is_strict_exhaustive() {
        let a = TrapLine {
            code: "E0001".into(),
            line: 1,
            col: 1,
        };
        let b = TrapLine {
            code: "E0009".into(),
            line: 2,
            col: 3,
        };
        let one = std::slice::from_ref(&a);
        let both = [a.clone(), b.clone()];
        // Exact multiset → clean.
        assert!(reconcile_diagnostic_traps(&both, &[b.clone(), a.clone()]).is_clean());
        // A declared trap that never fires.
        let r = reconcile_diagnostic_traps(&both, one);
        assert_eq!(r.unfired, vec![b.clone()]);
        assert!(r.untrapped.is_empty());
        // An actual diagnostic nobody trapped.
        let r = reconcile_diagnostic_traps(one, &[a.clone(), b.clone()]);
        assert!(r.unfired.is_empty());
        assert_eq!(r.untrapped, vec![b.clone()]);
        // Duplicates match one-for-one: two actual, one declared → one left.
        let r = reconcile_diagnostic_traps(one, &[a.clone(), a.clone()]);
        assert_eq!(r.untrapped, vec![a]);
    }

    #[test]
    fn render_blessed_round_trips_a_trap_block() {
        let test = crate::CkTest {
            pages: vec![crate::Page {
                path: "/a.ck".into(),
                source: "@\n".into(),
            }],
            expected: Vec::new(),
            traps: vec![TrapLine {
                code: "E0001".into(),
                line: 1,
                col: 1,
            }],
            tests_block: None,
            capability: None,
        };
        let blessed_once = render_blessed(&test, "lex");
        assert!(blessed_once.contains("# trap\n\nE0001: 1, 1\n"));
        let reparsed = parse(&blessed_once).unwrap();
        assert_eq!(reparsed.traps, test.traps);
        assert_eq!(render_blessed(&reparsed, "lex"), blessed_once);
    }
}
