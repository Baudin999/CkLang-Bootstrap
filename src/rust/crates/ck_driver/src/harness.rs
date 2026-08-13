//! The test-runner **reconciliation** — the harness side of `ckc test` (P2.1).
//!
//! A `test fn` runs as a compiled binary in the container and emits its
//! observations onto the meta stream (`TestStarted`, one `AssertEvaluated` per
//! assert, then `TestPassed` or `TestFailed`). This module reads those events
//! back and reconciles them into a per-test pass/fail report — the harvest side
//! of the compiler-level-testing model (`docs/impl/compiler-level-testing.md`).
//!
//! A failed **soft** assert is non-fatal: the test still runs to completion, so
//! a failing test's stream is a full `TestStarted … TestFailed` — its failure is
//! *reported*, never a crash. The suite verdict is binary and blocking
//! (`docs/testing.md`): any failing test fails the suite.
//!
//! **Today every verdict is vacuous** — see [`BODIES_ARE_DISPATCHED`].

use std::collections::HashMap;

use ck_wire::{ActorId, MetaEvent};

/// Whether the emitted test entry actually **dispatches** each `test fn` body.
///
/// `false` today, and it is the single most important fact about `ckc test`:
/// `tests/corpus/stdlib/Test.ck`'s `run_one` emits `TestStarted`, reads the
/// per-test failed flag, and emits the verdict — but the call *through* the
/// compiled body's address handle is staged until the genuine
/// `intrinsic.call_indirect` floor opcode lands. So no test body executes, no
/// `Assert` is ever reached, the failed flag is always 0, and **every test
/// reports passed no matter what it asserts**.
///
/// A green suite that proves nothing is worse than no suite, so this constant
/// is not a comment: while it is `false` the report carries
/// [`VACUOUS_BANNER`] above and below every run, the summary reads `VACUOUS`
/// rather than `ok`, and `ckc test` refuses to exit `0`
/// (`crate::test_cmd`). The dispatch slice flips it to `true` in the same
/// commit that lands the opcode — and `tests/capability/` moves
/// `a_discovered_test_verdict_is_vacuous.cktest` in that same commit.
pub const BODIES_ARE_DISPATCHED: bool = false;

/// The banner printed above and below every `ckc test` report while
/// [`BODIES_ARE_DISPATCHED`] is `false`.
const VACUOUS_BANNER: &str = "\
!! THESE RESULTS ARE VACUOUS — NO TEST BODY WAS EXECUTED.
!! The test entry starts each `test fn` and reports a verdict, but the call
!! into the compiled body is not lowered yet (Test.ck `run_one`, awaiting the
!! `intrinsic.call_indirect` floor opcode). Every test below reports `ok`
!! whatever it asserts; a failing assertion CANNOT show up here. Do not read
!! this run as evidence that anything passed.
";

/// One test's reconciled outcome: its name, whether it passed, and the rendered
/// failure lines (predicate + hint) for any soft assert that failed.
#[derive(Debug, Clone)]
pub struct TestResult {
    /// The test's display name (from `TestStarted`).
    pub name: String,
    /// Whether the test passed (`TestPassed` seen, no failed asserts).
    pub passed: bool,
    /// One `"<predicate> — <hint>"` line per failed soft assert.
    pub failures: Vec<String>,
}

/// The whole suite's reconciled report: one [`TestResult`] per `test fn` that
/// started, in stream order.
#[derive(Debug, Default)]
pub struct TestReport {
    /// The per-test results, in the order the tests started.
    pub tests: Vec<TestResult>,
}

impl TestReport {
    /// How many tests passed.
    #[must_use]
    pub fn passed_count(&self) -> usize {
        self.tests.iter().filter(|t| t.passed).count()
    }

    /// How many tests failed.
    #[must_use]
    pub fn failed_count(&self) -> usize {
        self.tests.iter().filter(|t| !t.passed).count()
    }

    /// Whether every started test passed (an empty suite trivially passes).
    #[must_use]
    pub fn all_passed(&self) -> bool {
        self.tests.iter().all(|t| t.passed)
    }

    /// Whether this report's verdicts mean anything at all: `false` while
    /// [`BODIES_ARE_DISPATCHED`] is `false`, because then no test body ran and
    /// every verdict is the floor's default. Kept separate from
    /// [`Self::all_passed`] — that one answers "what did the stream say", this
    /// one answers "is the stream worth believing" — so the CLI can refuse to
    /// exit `0` without pretending a test failed.
    #[must_use]
    pub const fn verdicts_are_meaningful(&self) -> bool {
        BODIES_ARE_DISPATCHED
    }

    /// A human-readable report: one line per test, then a summary. The failing
    /// tests list their failed assertions indented beneath them.
    ///
    /// While [`BODIES_ARE_DISPATCHED`] is `false` the whole report is wrapped
    /// in [`VACUOUS_BANNER`] — above *and* below, because a reader who scrolls
    /// to the summary must not be able to miss it — and the summary word is
    /// `VACUOUS`, never `ok`.
    #[must_use]
    pub fn render(&self) -> String {
        use std::fmt::Write as _;
        let mut out = String::new();
        if !BODIES_ARE_DISPATCHED {
            out.push_str(VACUOUS_BANNER);
            out.push('\n');
        }
        for test in &self.tests {
            if test.passed {
                let _ = writeln!(out, "test {} ... ok", test.name);
            } else {
                let _ = writeln!(out, "test {} ... FAILED", test.name);
                for failure in &test.failures {
                    let _ = writeln!(out, "    {failure}");
                }
            }
        }
        let verdict = match (BODIES_ARE_DISPATCHED, self.all_passed()) {
            (false, _) => "VACUOUS (no body ran)",
            (true, true) => "ok",
            (true, false) => "FAILED",
        };
        let _ = write!(
            out,
            "\ntest result: {verdict}. {} passed; {} failed\n",
            self.passed_count(),
            self.failed_count(),
        );
        if !BODIES_ARE_DISPATCHED {
            out.push('\n');
            out.push_str(VACUOUS_BANNER);
        }
        out
    }
}

/// Reconcile a meta-stream event sequence into a [`TestReport`]. Each
/// `TestStarted` opens a test (keyed by its actor id); `TestPassed` marks it
/// passed; `TestFailed` marks it failed and records its failed-assert lines.
#[must_use]
pub fn reconcile(events: &[MetaEvent]) -> TestReport {
    let mut report = TestReport::default();
    let mut index: HashMap<ActorId, usize> = HashMap::new();
    for event in events {
        match event {
            MetaEvent::TestStarted { actor, test_name } => {
                index.insert(*actor, report.tests.len());
                report.tests.push(TestResult {
                    name: test_name.clone(),
                    passed: false,
                    failures: Vec::new(),
                });
            }
            MetaEvent::TestPassed { actor, .. } => {
                if let Some(test) = index.get(actor).and_then(|i| report.tests.get_mut(*i)) {
                    test.passed = true;
                }
            }
            MetaEvent::TestFailed { actor, failed, .. } => {
                if let Some(test) = index.get(actor).and_then(|i| report.tests.get_mut(*i)) {
                    test.passed = false;
                    test.failures = failed.iter().map(render_failure).collect();
                }
            }
            _ => {}
        }
    }
    report
}

/// Render one failed assert as a `"<predicate> — <hint>"` line (the hint dropped
/// when absent).
fn render_failure(failed: &ck_wire::FailedAssert) -> String {
    match &failed.hint {
        Some(hint) if !hint.is_empty() => format!("{} — {hint}", failed.predicate),
        _ => failed.predicate.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::{BODIES_ARE_DISPATCHED, reconcile};
    use ck_span::{BytePos, FileId, Span};
    use ck_wire::{ActorId, AssertKind, FailedAssert, MetaEvent};

    fn site() -> Span {
        Span {
            file: FileId(0),
            start: BytePos(0),
            end: BytePos(0),
        }
    }

    #[test]
    fn a_passing_and_a_failing_test_reconcile_independently() {
        let events = vec![
            MetaEvent::TestStarted {
                actor: ActorId(1),
                test_name: "passes".to_owned(),
            },
            MetaEvent::AssertEvaluated {
                actor: ActorId(1),
                kind: AssertKind::Soft,
                predicate: "1 == 1".to_owned(),
                passed: true,
                hint: Some("holds".to_owned()),
                site: site(),
            },
            MetaEvent::TestPassed {
                actor: ActorId(1),
                test_name: "passes".to_owned(),
            },
            MetaEvent::TestStarted {
                actor: ActorId(2),
                test_name: "fails".to_owned(),
            },
            MetaEvent::AssertEvaluated {
                actor: ActorId(2),
                kind: AssertKind::Soft,
                predicate: "1 == 2".to_owned(),
                passed: false,
                hint: Some("differs".to_owned()),
                site: site(),
            },
            MetaEvent::TestFailed {
                actor: ActorId(2),
                test_name: "fails".to_owned(),
                failed: vec![FailedAssert {
                    kind: AssertKind::Soft,
                    predicate: "1 == 2".to_owned(),
                    hint: Some("differs".to_owned()),
                    site: site(),
                }],
            },
        ];
        let report = reconcile(&events);
        assert_eq!(report.tests.len(), 2);
        assert!(report.tests[0].passed, "the first test passed");
        assert!(!report.tests[1].passed, "the second test failed");
        assert_eq!(report.passed_count(), 1);
        assert_eq!(report.failed_count(), 1);
        assert!(!report.all_passed());
        assert_eq!(
            report.tests[1].failures,
            vec!["1 == 2 — differs".to_owned()]
        );
    }

    /// The vacuous-verdict guard, in three layers, all keyed off the ONE
    /// constant: while `BODIES_ARE_DISPATCHED` is false the rendered report
    /// must carry the banner, must not word its summary `ok`, and must report
    /// its verdicts as untrustworthy (which is what makes `ckc test` exit
    /// non-zero). Whoever lands the dispatch flips the constant and this test
    /// tells them, by failing, exactly which three places move with it.
    #[test]
    fn an_undispatched_suite_cannot_render_or_report_as_a_pass() {
        let report = reconcile(&[
            MetaEvent::TestStarted {
                actor: ActorId(1),
                test_name: "vacuous".to_owned(),
            },
            MetaEvent::TestPassed {
                actor: ActorId(1),
                test_name: "vacuous".to_owned(),
            },
        ]);
        let rendered = report.render();
        assert!(report.all_passed(), "the stream said passed");
        assert_eq!(
            report.verdicts_are_meaningful(),
            BODIES_ARE_DISPATCHED,
            "trustworthiness is the dispatch constant, nothing else"
        );
        if BODIES_ARE_DISPATCHED {
            assert!(
                !rendered.contains("VACUOUS"),
                "bodies dispatch now — the vacuous banner must be gone"
            );
            assert!(rendered.contains("test result: ok."));
        } else {
            assert!(
                rendered.contains("NO TEST BODY WAS EXECUTED"),
                "the banner must lead the report:\n{rendered}"
            );
            assert!(
                rendered.contains("test result: VACUOUS"),
                "the summary must not read `ok`:\n{rendered}"
            );
            assert!(
                !rendered.contains("test result: ok."),
                "an unexecuted suite must never render an `ok` result:\n{rendered}"
            );
        }
    }
}
