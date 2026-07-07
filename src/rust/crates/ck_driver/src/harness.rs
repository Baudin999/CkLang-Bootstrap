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
//! (`docs/decisions/decisions-assert-model.md` §8): any failing test fails the suite.

use std::collections::HashMap;

use ck_wire::{ActorId, MetaEvent};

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

    /// A human-readable report: one line per test, then a summary. The failing
    /// tests list their failed assertions indented beneath them.
    #[must_use]
    pub fn render(&self) -> String {
        use std::fmt::Write as _;
        let mut out = String::new();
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
        let _ = write!(
            out,
            "\ntest result: {}. {} passed; {} failed\n",
            if self.all_passed() { "ok" } else { "FAILED" },
            self.passed_count(),
            self.failed_count(),
        );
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
    use super::reconcile;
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
}
