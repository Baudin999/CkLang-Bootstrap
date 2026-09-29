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
//! One outcome line, one of seven forms — the places the pipeline can stop —
//! optionally preceded by the `entry:` line documented below:
//!
//! | line | meaning |
//! |---|---|
//! | `typecheck: E0706, E0708` | the front end rejects it with exactly these codes |
//! | `lower: WithMutTarget`    | F1 rejects it with this `ck_lower::LowerError` variant |
//! | `monomorphize: NoInstantiation` | LC6 stamping rejects it with this `ck_driver::compile::MonoError` variant |
//! | `codegen: Unsupported`    | F2 rejects it with this `ck_codegen::CodegenError` variant |
//! | `init: 101`               | the build ran `config`'s `init`, which exited with this nonzero code |
//! | `runs: 42`                | it compiles, links, and exits with this code |
//! | `tests: 1 passed, 0 failed` | `ckc test` compiles + runs its `test fn`s to this reconciled tally |
//!
//! **Why `monomorphize:` is its own form and not a shade of `codegen:`** (added
//! 2026-08-18). LC6 stamping is a real pipeline stage with its own refusals: it
//! runs in the DRIVER, after F1 lowered the entry body and before F2 sees
//! anything (`ck_driver::compile::fn_main::try_emit_fn_main`). A generic `fn`
//! reached with no manifest instantiation is not a construct the backend cannot
//! emit — it is a template nobody asked to be stamped, and folding it into
//! `codegen:` would make one word mean two stages, which Law 2 forbids. Before
//! this form the harness had no outcome for it at all and said so in its own
//! failure text ("give it its own `# capability` form rather than forcing it
//! into an existing one"); `impl_method_signature_size_param` is the cell that
//! made the gap measurable.
//!
//! **Why `init:` is its own form** (added 2026-09-29). A project whose
//! `config` names `init` runs it at build time, before `main` is compiled
//! (`docs/12-init.md`). When `init` exits nonzero the build stops there: the
//! program compiled, linked and ran, but it was not the program `runs:`
//! observes, and `main` was never compiled. The code is `init`'s own exit code,
//! 101 for a raise.
//!
//! **What `tests:` adds, and why it is a separate form** (added 2026-08-13 with
//! the `ckc test` revival). `runs:` drives `ckc run`, which by design ignores
//! `test fn` bodies entirely — so before this form the *entire* test runner was
//! unpinnable by the matrix, and the single most important fact about it had
//! nowhere machine-checked to live. A `tests:` cell asks the other entry point
//! and reconciles the harness's per-test tally, strictly and in both directions
//! like every other form. It has already earned its keep once: the cell over a
//! deliberately false predicate declared `1 passed, 0 failed` while no body was
//! dispatched, and failed — demanding `0 passed, 1 failed` — the moment the
//! `Floor::call_indirect` dispatch landed.
//!
//! # The `entry:` selector — WHERE a cell is observed (owner ruling #26)
//!
//! The outcome form used to be *both* the entry-point selector and the answer,
//! and the two are not the same question. "The `ckc test` entry, stopping at
//! codegen" had no expressible form: a `codegen:` declaration routed the cell
//! to `ckc run`, where `test fn` bodies are inert — so every test-path boundary
//! that stops before running was unpinnable, and the fact lived in prose, which
//! is exactly what the matrix exists to kill.
//!
//! `entry:` splits the axes. It is an optional FIRST line of the block, and it
//! chooses only **which command is asked**:
//!
//! ```text
//! # capability
//!
//! entry: test
//! lower: WithMutTarget
//! ```
//!
//! - The admitted value is **`test`, and nothing else**. `run` is the implicit
//!   default and is not writable — writing it is a fixture parse error, as is
//!   any other value. Values are added when a real entry point needs one, never
//!   speculatively.
//! - It is **orthogonal to the outcome form**: it changes nothing about what an
//!   outcome MEANS, only where it is observed. All seven outcome forms keep their
//!   meaning under either entry, and the observer still reports the REAL stage
//!   the compiler stopped at — a test-entry cell that dies in F1 reports its
//!   `lower:` line and fails loudly, in both directions, like every other cell.
//! - A `tests:` outcome **implies** `entry: test` — a per-test tally is only
//!   observable there — so the line is redundant on one and refused, keeping one
//!   spelling per fact.
//!
//! The outcome is always observed, never declared.
//!
//! The failure forms name the error **variant**, never a substring of the
//! rendered message: rewording a diagnostic must not move a cell. Variants are
//! carried as plain strings here because this crate is front-end-only — the
//! capability harness (`ck_driver/tests/capability.rs`) owns the mapping from a
//! real `LowerError` / `MonoError` / `CodegenError` to its name.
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
    /// LC6 monomorphization — the driver's template stamping — rejected it.
    ///
    /// Between [`Self::Lower`] and [`Self::Codegen`] because that is where it
    /// runs: the entry body is lowered first, its transitive callees are then
    /// discovered and stamped, and only the settled set reaches F2.
    Monomorphize,
    /// F2 codegen (Floor IR → Cranelift → object) rejected it.
    Codegen,
    /// The build-time `init` ran and exited nonzero, so `main` never compiled.
    Init,
    /// It compiled, linked, and ran.
    ///
    /// `Runs` and `Tests` are the two *entry points*, not two depths: they sit
    /// at the same distance through the pipeline (both assembled and executed),
    /// and `Tests` orders last only so a cell that moved between them reports
    /// "the same stage, with a different result" rather than a bogus direction.
    Runs,
    /// `ckc test` compiled, linked, and ran the app's `test fn`s.
    Tests,
}

impl Stage {
    /// The directive keyword this stage is written with.
    #[must_use]
    pub const fn keyword(self) -> &'static str {
        match self {
            Self::Typecheck => "typecheck",
            Self::Lower => "lower",
            Self::Monomorphize => "monomorphize",
            Self::Codegen => "codegen",
            Self::Init => "init",
            Self::Runs => "runs",
            Self::Tests => "tests",
        }
    }
}

/// Which compiler entry point a cell is observed through — the `entry:` line's
/// value. Orthogonal to [`Capability`]: it selects the command that is asked,
/// never what the answer means.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Entry {
    /// `ckc run` — the implicit default, never written in a fixture.
    #[default]
    Run,
    /// `ckc test` — written as `entry: test`, or implied by a `tests:` outcome.
    Test,
}

/// A whole `# capability` block: the entry point it is observed through, and
/// the outcome observed there. The two axes are independent by construction —
/// every [`Capability`] form is reachable under either [`Entry`].
///
/// The one dependency runs the other way and is normalized in [`Self::new`]: a
/// `tests:` outcome is only *observable* on the test entry, so it pins the
/// entry rather than the entry pinning it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityCell {
    entry: Entry,
    outcome: Capability,
}

impl CapabilityCell {
    /// Pair an entry with an outcome, normalizing the one combination that
    /// cannot exist: a `tests:` tally is always a test-entry observation.
    #[must_use]
    pub fn new(entry: Entry, outcome: Capability) -> Self {
        let entry = if matches!(outcome, Capability::Tests { .. }) {
            Entry::Test
        } else {
            entry
        };
        Self { entry, outcome }
    }

    /// The entry point this cell is observed through.
    #[must_use]
    pub const fn entry(&self) -> Entry {
        self.entry
    }

    /// The outcome observed there.
    #[must_use]
    pub const fn outcome(&self) -> &Capability {
        &self.outcome
    }
}

impl fmt::Display for CapabilityCell {
    /// The canonical block body: the `entry:` line only when it carries
    /// information — never beside a `tests:` outcome, which already implies it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.entry == Entry::Test && !matches!(self.outcome, Capability::Tests { .. }) {
            writeln!(f, "entry: test")?;
        }
        write!(f, "{}", self.outcome)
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
    /// LC6 monomorphization rejected it with this
    /// `ck_driver::compile::MonoError` variant name.
    Monomorphize(String),
    /// F2 codegen rejected it with this `ck_codegen::CodegenError` variant name.
    Codegen(String),
    /// The build ran `config`'s `init`, which exited with this nonzero code.
    Init(i32),
    /// It compiled, linked, and exited with this process exit code.
    Runs(i32),
    /// `ckc test` compiled, linked, and ran the app's `test fn`s to this
    /// reconciled tally. The tally — not the process exit code — because the
    /// exit code of a test suite also carries the runner's own trustworthiness
    /// gate, and a cell must pin what the TESTS did.
    Tests {
        /// How many discovered tests the meta stream reported as passed.
        passed: usize,
        /// How many it reported as failed.
        failed: usize,
    },
}

impl Capability {
    /// The [`Stage`] this outcome stops at.
    #[must_use]
    pub const fn stage(&self) -> Stage {
        match self {
            Self::Typecheck(_) => Stage::Typecheck,
            Self::Lower(_) => Stage::Lower,
            Self::Monomorphize(_) => Stage::Monomorphize,
            Self::Codegen(_) => Stage::Codegen,
            Self::Init(_) => Stage::Init,
            Self::Runs(_) => Stage::Runs,
            Self::Tests { .. } => Stage::Tests,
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
            Self::Monomorphize(kind) => write!(f, "monomorphize: {kind}"),
            Self::Codegen(kind) => write!(f, "codegen: {kind}"),
            Self::Init(code) => write!(f, "init: {code}"),
            Self::Runs(code) => write!(f, "runs: {code}"),
            Self::Tests { passed, failed } => {
                write!(f, "tests: {passed} passed, {failed} failed")
            }
        }
    }
}

/// Parse the body of a `# capability` block — an optional `entry:` line
/// followed by exactly one outcome line, in one of the seven forms documented on
/// this module.
///
/// # Errors
/// Returns a [`ParseError`] (located at `lineno`, the block's first content
/// line) when the block is empty, holds more than one outcome line, carries an
/// `entry:` line anywhere but first or with an inadmissible value, names an
/// unknown keyword, or carries an unreadable payload.
pub fn parse_capability(body: &str, lineno: usize) -> Result<CapabilityCell, ParseError> {
    let mut lines = body.lines().map(str::trim).filter(|l| !l.is_empty());
    let Some(first) = lines.next() else {
        return Err(bad(lineno, "`# capability` block is empty".to_owned()));
    };
    let (entry, outcome_line) = match first.strip_prefix("entry:") {
        Some(value) => {
            let entry = parse_entry(value.trim(), lineno)?;
            let outcome = lines.next().ok_or_else(|| {
                bad(
                    lineno,
                    "`# capability` block declares an `entry:` but no outcome line".to_owned(),
                )
            })?;
            (entry, outcome)
        }
        None => (Entry::Run, first),
    };
    if let Some(extra) = lines.next() {
        let message = if extra.starts_with("entry:") {
            "`entry:` must be the FIRST line of a `# capability` block".to_owned()
        } else {
            "`# capability` block must hold exactly one outcome line".to_owned()
        };
        return Err(bad(lineno, message));
    }
    let outcome = parse_outcome(outcome_line, lineno)?;
    if entry == Entry::Test && matches!(outcome, Capability::Tests { .. }) {
        return Err(bad(
            lineno,
            "`entry: test` is redundant on a `tests:` outcome — a per-test tally is \
             only observable on the test entry. Drop the `entry:` line."
                .to_owned(),
        ));
    }
    Ok(CapabilityCell::new(entry, outcome))
}

/// `entry: test` — the sole admitted value. `run` is the implicit default and
/// is deliberately NOT writable: one spelling per fact, and the value set grows
/// only when a real entry point needs it (owner ruling #26).
fn parse_entry(value: &str, lineno: usize) -> Result<Entry, ParseError> {
    match value {
        "test" => Ok(Entry::Test),
        "run" => Err(bad(
            lineno,
            "`entry: run` is not written — `run` is the implicit default. Drop the line."
                .to_owned(),
        )),
        other => Err(bad(
            lineno,
            format!("unknown `entry:` value `{other}`; the only admitted value is `test`"),
        )),
    }
}

/// One outcome line — `<stage>: <detail>`.
fn parse_outcome(line: &str, lineno: usize) -> Result<Capability, ParseError> {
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
        "monomorphize" => parse_variant(Capability::Monomorphize, payload, "monomorphize", lineno),
        "codegen" => parse_variant(Capability::Codegen, payload, "codegen", lineno),
        "init" => match payload.parse::<i32>() {
            Ok(code) if code != 0 => Ok(Capability::Init(code)),
            _ => Err(bad(
                lineno,
                format!("`init:` needs `init`'s nonzero exit code, got `{payload}`"),
            )),
        },
        "runs" => payload.parse::<i32>().map(Capability::Runs).map_err(|_| {
            bad(
                lineno,
                format!("`runs:` needs an integer exit code, got `{payload}`"),
            )
        }),
        "tests" => parse_tests(payload, lineno),
        other => Err(bad(
            lineno,
            format!(
                "unknown `# capability` stage `{other}`; expected one of \
                 typecheck / lower / monomorphize / codegen / init / runs / tests"
            ),
        )),
    }
}

/// `tests: 1 passed, 0 failed` — the reconciled per-test tally of a `ckc test`
/// run. Spelled out in words rather than as a bare pair so a cell cannot be
/// misread the wrong way round: which number is which is the whole content of
/// a test-suite verdict.
fn parse_tests(payload: &str, lineno: usize) -> Result<Capability, ParseError> {
    let malformed = || {
        bad(
            lineno,
            format!("`tests:` needs `<n> passed, <n> failed`, got `{payload}`"),
        )
    };
    let (left, right) = payload.split_once(',').ok_or_else(malformed)?;
    let passed = count_labelled(left, "passed").ok_or_else(malformed)?;
    let failed = count_labelled(right, "failed").ok_or_else(malformed)?;
    Ok(Capability::Tests { passed, failed })
}

/// `"  2 passed "` with `label = "passed"` → `Some(2)`; anything else `None`.
fn count_labelled(part: &str, label: &str) -> Option<usize> {
    let rest = part.trim().strip_suffix(label)?;
    rest.trim().parse::<usize>().ok()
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

/// `lower:` / `monomorphize:` / `codegen: <Variant>` — a bare Rust
/// enum-variant name.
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
    pub declared: CapabilityCell,
    /// What the compiler actually did — observed through the entry the fixture
    /// selected, so a mismatch is always about the outcome, never about where
    /// the observation was taken.
    pub actual: CapabilityCell,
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
        let direction = match actual.outcome().stage().cmp(&declared.outcome().stage()) {
            std::cmp::Ordering::Greater => {
                "the cell moved FORWARD — it now gets further through the pipeline"
            }
            std::cmp::Ordering::Less => "the cell REGRESSED — it now stops earlier in the pipeline",
            std::cmp::Ordering::Equal => {
                "the cell stops at the same stage, with a different result"
            }
        };
        format!(
            "capability mismatch: {direction}.\n  declared:\n{d}\n  actual:\n{a}\n\
             Write the `# capability` block as exactly:\n\n{actual}\n\n\
             in the same commit as the change that moved it (ratchets only ratchet).",
            d = indent(declared),
            a = indent(actual),
        )
    }
}

/// Every line of a block body indented four spaces, for the report's two
/// side-by-side quotes (a cell body can be two lines).
fn indent(cell: &CapabilityCell) -> String {
    cell.to_string()
        .lines()
        .map(|l| format!("    {l}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Reconcile a declared `# capability` against the observed outcome.
#[must_use]
pub fn reconcile_capability(
    declared: &CapabilityCell,
    actual: &CapabilityCell,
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

    /// The run-entry cell for an outcome — what every fixture without an
    /// `entry:` line parses to.
    fn on_run(outcome: Capability) -> CapabilityCell {
        CapabilityCell::new(Entry::Run, outcome)
    }

    #[test]
    fn parses_and_renders_the_tests_tally() {
        let parsed = parse_capability("tests: 2 passed, 1 failed\n", 1).unwrap();
        assert_eq!(
            parsed,
            on_run(Capability::Tests {
                passed: 2,
                failed: 1
            })
        );
        // A `tests:` outcome IMPLIES the test entry — the tally is observable
        // nowhere else — so it carries that entry without writing the line.
        assert_eq!(parsed.entry(), Entry::Test);
        // Round-trips through its own rendering, so bless can never re-spell it.
        assert_eq!(parsed.to_string(), "tests: 2 passed, 1 failed");
        assert_eq!(parse_capability(&parsed.to_string(), 1).unwrap(), parsed);
        // The two counts are labelled, so they cannot silently swap.
        assert_ne!(
            parse_capability("tests: 1 passed, 2 failed\n", 1).unwrap(),
            parsed
        );
    }

    #[test]
    fn parses_the_five_non_tally_outcome_forms() {
        assert_eq!(
            parse_capability("runs: 42\n", 1).unwrap(),
            on_run(Capability::Runs(42))
        );
        assert_eq!(
            parse_capability("lower: WithMutTarget\n", 1).unwrap(),
            on_run(Capability::Lower("WithMutTarget".into()))
        );
        assert_eq!(
            parse_capability("monomorphize: NoInstantiation\n", 1).unwrap(),
            on_run(Capability::Monomorphize("NoInstantiation".into()))
        );
        assert_eq!(
            parse_capability("codegen: Unsupported\n", 1).unwrap(),
            on_run(Capability::Codegen("Unsupported".into()))
        );
        assert_eq!(
            parse_capability("typecheck: E0708, E0706\n", 1).unwrap(),
            on_run(Capability::Typecheck(vec!["E0706".into(), "E0708".into()]))
        );
    }

    /// `monomorphize:` is a PEER of the other failure forms, not a shade of
    /// `codegen:`: it round-trips through its own rendering, it validates its
    /// payload with the same variant-name rule, and it orders strictly between
    /// `lower:` and `codegen:` — the place LC6 stamping actually runs.
    #[test]
    fn monomorphize_is_a_peer_of_the_other_failure_forms() {
        let cell = parse_capability("monomorphize: NoInstantiation\n", 1).unwrap();
        assert_eq!(cell.to_string(), "monomorphize: NoInstantiation");
        assert_eq!(parse_capability(&cell.to_string(), 1).unwrap(), cell);
        assert_eq!(cell.outcome().stage(), Stage::Monomorphize);
        assert!(Stage::Lower < Stage::Monomorphize);
        assert!(Stage::Monomorphize < Stage::Codegen);
        // A cell that stopped at codegen and now stops at stamping REGRESSED,
        // and one that got past stamping to codegen moved FORWARD.
        let mono = on_run(Capability::Monomorphize("NoInstantiation".into()));
        let codegen = on_run(Capability::Codegen("Unsupported".into()));
        assert!(
            reconcile_capability(&codegen, &mono)
                .report()
                .contains("REGRESSED")
        );
        assert!(
            reconcile_capability(&mono, &codegen)
                .report()
                .contains("FORWARD")
        );
    }

    /// `init:` round-trips, orders between `codegen:` and `runs:`, and holds
    /// only a nonzero code: an `init` that exits 0 lets the build go on.
    #[test]
    fn init_is_the_stage_between_codegen_and_runs() {
        let cell = parse_capability("init: 101\n", 1).unwrap();
        assert_eq!(cell, on_run(Capability::Init(101)));
        assert_eq!(cell.to_string(), "init: 101");
        assert!(Stage::Codegen < Stage::Init && Stage::Init < Stage::Runs);
        assert!(parse_capability("init: 0\n", 1).is_err());
        assert!(parse_capability("init: raised\n", 1).is_err());
    }

    /// The `entry:` axis is ORTHOGONAL: every outcome form keeps its identity
    /// under `entry: test`, and only the entry differs.
    #[test]
    fn the_entry_line_is_orthogonal_to_every_outcome_form() {
        for outcome in [
            Capability::Runs(42),
            Capability::Lower("WithMutTarget".into()),
            Capability::Monomorphize("NoInstantiation".into()),
            Capability::Codegen("Unsupported".into()),
            Capability::typecheck(["E0728".to_owned()]),
        ] {
            let text = format!("entry: test\n{outcome}\n");
            let cell = parse_capability(&text, 1).unwrap();
            assert_eq!(cell.entry(), Entry::Test);
            assert_eq!(
                cell.outcome(),
                &outcome,
                "the outcome is unchanged by entry"
            );
            assert_ne!(cell, on_run(outcome), "the two entries do not collapse");
            // Canonical, so bless round-trips a two-line block byte-for-byte.
            assert_eq!(cell.to_string(), text.trim_end());
            assert_eq!(parse_capability(&cell.to_string(), 1).unwrap(), cell);
        }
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
            ("monomorphize: no_instantiation\n", "error-variant name"),
            ("typecheck: nope\n", "E0706"),
            ("tests: 1 passed\n", "<n> passed, <n> failed"),
            ("tests: one passed, 0 failed\n", "<n> passed, <n> failed"),
            ("tests: 1 ok, 0 failed\n", "<n> passed, <n> failed"),
            // The `entry:` axis: one admitted value, one position, one spelling.
            ("entry: run\nruns: 0\n", "implicit default"),
            ("entry: check\nruns: 0\n", "only admitted value is `test`"),
            ("entry: test\n", "no outcome line"),
            ("runs: 0\nentry: test\n", "FIRST line"),
            ("entry: test\ntests: 1 passed, 0 failed\n", "redundant"),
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
        let runs = on_run(Capability::Runs(42));
        let lower = on_run(Capability::Lower("WithMutTarget".into()));
        assert!(reconcile_capability(&runs, &runs).is_clean());

        let forward = reconcile_capability(&lower, &runs);
        assert!(!forward.is_clean());
        assert!(forward.report().contains("FORWARD"));

        let backward = reconcile_capability(&runs, &lower);
        assert!(!backward.is_clean());
        assert!(backward.report().contains("REGRESSED"));

        let sideways = reconcile_capability(&runs, &on_run(Capability::Runs(7)));
        assert!(!sideways.is_clean());
        assert!(sideways.report().contains("same stage"));
    }

    /// A test-entry cell that moves reports the WHOLE block to write, entry
    /// line included — otherwise the fix instruction would silently re-home the
    /// cell onto the run path.
    #[test]
    fn a_moved_test_entry_cell_reports_its_entry_line() {
        let declared = CapabilityCell::new(Entry::Test, Capability::Lower("WithMutTarget".into()));
        let actual = CapabilityCell::new(Entry::Test, Capability::Codegen("Unsupported".into()));
        let report = reconcile_capability(&declared, &actual).report();
        assert!(report.contains("FORWARD"));
        assert!(report.contains("entry: test\ncodegen: Unsupported"));
    }

    #[test]
    fn capability_block_round_trips_through_bless() {
        let src = "# page: /Main.ck\n\nmod Main\n\n# capability\n\nruns: 42\n";
        let test = parse(src).unwrap();
        assert_eq!(test.capability, Some(on_run(Capability::Runs(42))));
        let blessed = render_blessed(&test, "capability");
        assert!(blessed.contains("# capability\n\nruns: 42\n"));
        assert_eq!(parse(&blessed).unwrap().capability, test.capability);
    }

    #[test]
    fn a_test_entry_block_round_trips_through_bless() {
        let src =
            "# page: /Main.ck\n\nmod Main\n\n# capability\n\nentry: test\nlower: WithMutTarget\n";
        let test = parse(src).unwrap();
        let blessed = render_blessed(&test, "capability");
        assert!(blessed.contains("# capability\n\nentry: test\nlower: WithMutTarget\n"));
        assert_eq!(parse(&blessed).unwrap().capability, test.capability);
    }

    #[test]
    fn parse_rejects_duplicate_capability_block() {
        let src = "# page: /a.ck\n\nx\n\n# capability\n\nruns: 1\n\n# capability\n\nruns: 2\n";
        let err = parse(src).unwrap_err();
        assert!(err.message.contains("duplicate"));
    }
}
