//! The `# capability` block: the **back half** of the pipeline, declared.
//!
//! The four front-end topics (`lex` / `parser` / `resolve` / `types`) observe the
//! compiler through the surfaces [`crate::render`] produces — a token dump, a CST
//! dump, diagnostics. Lowering, codegen, and *running* have no such surface: a
//! program either reaches the container or it does not, and the only honest
//! observation is the **outcome**. `# capability` is that observation, authored
//! (never blessed) exactly like [`crate::TrapLine`]:
//!
//! ```text
//! # capability
//!
//! runs: 42
//! ```
//!
//! One line, one of four forms — the four places the pipeline can stop:
//!
//! | line | meaning |
//! |---|---|
//! | `typecheck: E0706, E0708` | the front end rejects it with exactly these codes |
//! | `lower: WithMutTarget`    | F1 rejects it with this `ck_lower::LowerError` variant |
//! | `codegen: Unsupported`    | F2 rejects it with this `ck_codegen::CodegenError` variant |
//! | `runs: 42`                | it compiles, links, and exits with this code |
//!
//! The failure forms name the error **variant**, never a substring of the
//! rendered message: rewording a diagnostic must not move a cell. Variants are
//! carried as plain strings here because this crate is front-end-only — the
//! capability harness (`ck_driver/tests/capability.rs`) owns the mapping from a
//! real `LowerError` / `CodegenError` to its name.
//!
//! Reconciliation is **strict** in both directions, the same policy
//! [`crate::reconcile_diagnostic_traps`] applies to `# trap`: a cell that starts
//! working fails just as loudly as one that stops working, so the declaration is
//! updated in the same commit as the fix (the ratchet rule).

use std::fmt;

use crate::ParseError;

/// Where in the pipeline a cell stops. Ordered **by how far the program got**,
/// so a reconciliation can say which *direction* a cell moved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    /// The front end (resolution + the type checker) rejected it.
    Typecheck,
    /// F1 lowering (HIR → Floor IR) rejected it.
    Lower,
    /// F2 codegen (Floor IR → Cranelift → object) rejected it.
    Codegen,
    /// It compiled, linked, and ran.
    Runs,
}

impl Stage {
    /// The directive keyword this stage is written with.
    #[must_use]
    pub const fn keyword(self) -> &'static str {
        match self {
            Self::Typecheck => "typecheck",
            Self::Lower => "lower",
            Self::Codegen => "codegen",
            Self::Runs => "runs",
        }
    }
}

/// One declared (or observed) capability-matrix outcome — the body of a
/// `# capability` block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Capability {
    /// The front end rejected the program with exactly this multiset of
    /// diagnostic codes (held sorted, so equality is order-independent).
    Typecheck(Vec<String>),
    /// F1 lowering rejected it with this `ck_lower::LowerError` variant name.
    Lower(String),
    /// F2 codegen rejected it with this `ck_codegen::CodegenError` variant name.
    Codegen(String),
    /// It compiled, linked, and exited with this process exit code.
    Runs(i32),
}

impl Capability {
    /// The [`Stage`] this outcome stops at.
    #[must_use]
    pub const fn stage(&self) -> Stage {
        match self {
            Self::Typecheck(_) => Stage::Typecheck,
            Self::Lower(_) => Stage::Lower,
            Self::Codegen(_) => Stage::Codegen,
            Self::Runs(_) => Stage::Runs,
        }
    }

    /// Build the front-end outcome from unsorted codes, normalizing the order so
    /// two multisets compare equal regardless of emission order.
    #[must_use]
    pub fn typecheck<I: IntoIterator<Item = String>>(codes: I) -> Self {
        let mut codes: Vec<String> = codes.into_iter().collect();
        codes.sort();
        Self::Typecheck(codes)
    }
}

impl fmt::Display for Capability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Typecheck(codes) => write!(f, "typecheck: {}", codes.join(", ")),
            Self::Lower(kind) => write!(f, "lower: {kind}"),
            Self::Codegen(kind) => write!(f, "codegen: {kind}"),
            Self::Runs(code) => write!(f, "runs: {code}"),
        }
    }
}

/// Parse the body of a `# capability` block — exactly one non-blank line in one
/// of the four forms documented on this module.
///
/// # Errors
/// Returns a [`ParseError`] (located at `lineno`, the block's first content
/// line) when the block is empty, holds more than one line, names an unknown
/// keyword, or carries an unreadable payload.
pub fn parse_capability(body: &str, lineno: usize) -> Result<Capability, ParseError> {
    let mut lines = body.lines().map(str::trim).filter(|l| !l.is_empty());
    let Some(line) = lines.next() else {
        return Err(bad(lineno, "`# capability` block is empty".to_owned()));
    };
    if lines.next().is_some() {
        return Err(bad(
            lineno,
            "`# capability` block must hold exactly one outcome line".to_owned(),
        ));
    }
    let (keyword, payload) = line.split_once(':').ok_or_else(|| {
        bad(
            lineno,
            format!("`# capability` line must be `<stage>: <detail>`, got `{line}`"),
        )
    })?;
    let payload = payload.trim();
    match keyword.trim() {
        "typecheck" => parse_typecheck(payload, lineno),
        "lower" => parse_variant(Capability::Lower, payload, "lower", lineno),
        "codegen" => parse_variant(Capability::Codegen, payload, "codegen", lineno),
        "runs" => payload.parse::<i32>().map(Capability::Runs).map_err(|_| {
            bad(
                lineno,
                format!("`runs:` needs an integer exit code, got `{payload}`"),
            )
        }),
        other => Err(bad(
            lineno,
            format!(
                "unknown `# capability` stage `{other}`; expected one of \
                 typecheck / lower / codegen / runs"
            ),
        )),
    }
}

/// `typecheck: E0706, E0708` — a non-empty, comma-separated list of `E####`
/// diagnostic codes.
fn parse_typecheck(payload: &str, lineno: usize) -> Result<Capability, ParseError> {
    let mut codes = Vec::new();
    for raw in payload.split(',') {
        let code = raw.trim();
        let well_formed = code.len() >= 2
            && code.starts_with('E')
            && code[1..].bytes().all(|b| b.is_ascii_digit());
        if !well_formed {
            return Err(bad(
                lineno,
                format!("`typecheck:` codes must look like `E0706`, got `{code}`"),
            ));
        }
        codes.push(code.to_owned());
    }
    if codes.is_empty() {
        return Err(bad(
            lineno,
            "`typecheck:` needs at least one diagnostic code".to_owned(),
        ));
    }
    Ok(Capability::typecheck(codes))
}

/// `lower: <Variant>` / `codegen: <Variant>` — a bare Rust enum-variant name.
fn parse_variant(
    build: fn(String) -> Capability,
    payload: &str,
    keyword: &str,
    lineno: usize,
) -> Result<Capability, ParseError> {
    let well_formed = payload
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_uppercase())
        && payload.chars().all(|c| c.is_ascii_alphanumeric());
    if !well_formed {
        return Err(bad(
            lineno,
            format!(
                "`{keyword}:` needs an error-variant name like `WithMutTarget`, got `{payload}`"
            ),
        ));
    }
    Ok(build(payload.to_owned()))
}

fn bad(line: usize, message: String) -> ParseError {
    ParseError { line, message }
}

/// The result of reconciling a fixture's declared `# capability` against the
/// outcome the compiler produced. Strict: any difference is a failure, in either
/// direction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityReconciliation {
    /// What the fixture declared.
    pub declared: Capability,
    /// What the compiler actually did.
    pub actual: Capability,
}

impl CapabilityReconciliation {
    /// True iff the compiler did exactly what the fixture declared.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.declared == self.actual
    }

    /// A one-paragraph failure report naming which **direction** the cell moved,
    /// and the exact line to write to re-declare it.
    #[must_use]
    pub fn report(&self) -> String {
        let (declared, actual) = (&self.declared, &self.actual);
        let direction = match actual.stage().cmp(&declared.stage()) {
            std::cmp::Ordering::Greater => {
                "the cell moved FORWARD — it now gets further through the pipeline"
            }
            std::cmp::Ordering::Less => "the cell REGRESSED — it now stops earlier in the pipeline",
            std::cmp::Ordering::Equal => {
                "the cell stops at the same stage, with a different result"
            }
        };
        format!(
            "capability mismatch: {direction}.\n  declared: {declared}\n  actual:   {actual}\n\
             Update the `# capability` block to `{actual}` in the same commit as the change \
             that moved it (ratchets only ratchet)."
        )
    }
}

/// Reconcile a declared `# capability` against the observed outcome.
#[must_use]
pub fn reconcile_capability(
    declared: &Capability,
    actual: &Capability,
) -> CapabilityReconciliation {
    CapabilityReconciliation {
        declared: declared.clone(),
        actual: actual.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parse, render_blessed};

    #[test]
    fn parses_the_four_outcome_forms() {
        assert_eq!(
            parse_capability("runs: 42\n", 1).unwrap(),
            Capability::Runs(42)
        );
        assert_eq!(
            parse_capability("lower: WithMutTarget\n", 1).unwrap(),
            Capability::Lower("WithMutTarget".into())
        );
        assert_eq!(
            parse_capability("codegen: Unsupported\n", 1).unwrap(),
            Capability::Codegen("Unsupported".into())
        );
        assert_eq!(
            parse_capability("typecheck: E0708, E0706\n", 1).unwrap(),
            Capability::Typecheck(vec!["E0706".into(), "E0708".into()])
        );
    }

    #[test]
    fn rejects_malformed_capability_lines() {
        for (body, needle) in [
            ("", "empty"),
            ("runs: 1\nruns: 2\n", "exactly one"),
            ("runs 42\n", "<stage>: <detail>"),
            ("walks: 42\n", "unknown"),
            ("runs: forty\n", "integer exit code"),
            ("lower: with_mut\n", "error-variant name"),
            ("typecheck: nope\n", "E0706"),
        ] {
            let err = parse_capability(body, 7).unwrap_err();
            assert_eq!(err.line, 7);
            assert!(
                err.message.contains(needle),
                "body {body:?}: message {:?} lacked {needle:?}",
                err.message
            );
        }
    }

    #[test]
    fn typecheck_codes_compare_order_independently() {
        let a = Capability::typecheck(["E0708".to_owned(), "E0706".to_owned()]);
        let b = Capability::typecheck(["E0706".to_owned(), "E0708".to_owned()]);
        assert_eq!(a, b);
        assert_eq!(a.to_string(), "typecheck: E0706, E0708");
    }

    #[test]
    fn reconcile_is_strict_in_both_directions() {
        let runs = Capability::Runs(42);
        let lower = Capability::Lower("WithMutTarget".into());
        assert!(reconcile_capability(&runs, &runs).is_clean());

        let forward = reconcile_capability(&lower, &runs);
        assert!(!forward.is_clean());
        assert!(forward.report().contains("FORWARD"));

        let backward = reconcile_capability(&runs, &lower);
        assert!(!backward.is_clean());
        assert!(backward.report().contains("REGRESSED"));

        let sideways = reconcile_capability(&runs, &Capability::Runs(7));
        assert!(!sideways.is_clean());
        assert!(sideways.report().contains("same stage"));
    }

    #[test]
    fn capability_block_round_trips_through_bless() {
        let src = "# page: /Main.ck\n\nmod Main\n\n# capability\n\nruns: 42\n";
        let test = parse(src).unwrap();
        assert_eq!(test.capability, Some(Capability::Runs(42)));
        let blessed = render_blessed(&test, "capability");
        assert!(blessed.contains("# capability\n\nruns: 42\n"));
        assert_eq!(parse(&blessed).unwrap().capability, test.capability);
    }

    #[test]
    fn parse_rejects_duplicate_capability_block() {
        let src = "# page: /a.ck\n\nx\n\n# capability\n\nruns: 1\n\n# capability\n\nruns: 2\n";
        let err = parse(src).unwrap_err();
        assert!(err.message.contains("duplicate"));
    }
}
