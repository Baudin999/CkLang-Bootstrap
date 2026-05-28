//! `Testing::trap` reconciliation against a recorded [`ck_rt::MetaStream`].
//!
//! Per `docs/compiler-level-testing.md`, a test asserts that **specific
//! failures occur and no other failures occur**. v0 of the surface lives in
//! Rust — the `.cktest` `# tests` block is not yet evaluated as CkLang code
//! (post-self-hosting bridges that gap) — so integration tests construct
//! [`Trap`]s programmatically and call [`reconcile_traps`] against the meta
//! events the runtime produced.
//!
//! Today the trap kinds R1 supports are the two assert axes
//! (`docs/assert.md`): a fatal `Assert::guard` violation, and a failed soft
//! assert. The other rows of the spec's trap table
//! (`docs/compiler-level-testing.md` · "What `trap` traps") — typed errors,
//! `Panic::raise` payloads, compile diagnostics — land alongside the runtime
//! orders that introduce them (R4 / R5) and the diagnostic harness wiring.

use ck_rt::{AssertKind, FailedAssert, MetaEvent};

/// One declared `trap<T>` expectation. The `predicate_substring` is the
/// optional second-arg overload from `Testing::trap<T>(payload, "...")` —
/// matching requires the substring appear in the rendered predicate so
/// error-message UX can evolve without breaking tests (per the spec's
/// "structured-fields, optionally + message substring" rule).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trap {
    /// `trap<AssertViolation>(…)` — a fatal `Assert::guard` failure.
    AssertViolation {
        /// If `Some`, the failure's predicate text must contain this string.
        /// `None` accepts any guard violation.
        predicate_substring: Option<String>,
    },
    /// A failed soft assert. The spec routes soft failures through the meta
    /// stream rather than through `trap` in production, but trapping them is
    /// the test-writer's hook for "I expect this soft assert to fail and the
    /// suite should pass anyway."
    SoftAssertFailure {
        /// If `Some`, the failure's predicate text must contain this string.
        predicate_substring: Option<String>,
    },
}

impl Trap {
    fn matches(&self, fa: &FailedAssert) -> bool {
        match (self, fa.kind) {
            (
                Self::AssertViolation {
                    predicate_substring,
                },
                AssertKind::Guard,
            )
            | (
                Self::SoftAssertFailure {
                    predicate_substring,
                },
                AssertKind::Soft,
            ) => predicate_substring
                .as_deref()
                .is_none_or(|s| fa.predicate.contains(s)),
            _ => false,
        }
    }
}

/// The result of a trap-reconciliation pass: every actual failure that was not
/// consumed by some declared trap, and every declared trap that no actual
/// failure consumed. A clean pass has both lists empty — exactly the spec's
/// strict-exhaustiveness rule.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Reconciliation {
    pub untrapped_failures: Vec<FailedAssert>,
    pub unconsumed_traps: Vec<Trap>,
}

impl Reconciliation {
    /// True iff every declared trap fired and no unexpected failure did.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.untrapped_failures.is_empty() && self.unconsumed_traps.is_empty()
    }
}

/// Reconcile `traps` against the failures recorded in `events`. The walk is:
///
/// 1. Collect every `FailedAssert` carried by `MetaEvent::TestFailed`'s
///    `failed` field — that is the canonical, ordered failure list per
///    `docs/meta-substrate.md`.
/// 2. For each failure, scan the **remaining** traps in declared order; the
///    first matching trap is consumed.
/// 3. After the walk: any failure that found no trap is *untrapped*, any
///    trap that consumed nothing is *unconsumed*. A test passes iff both
///    are empty (per `docs/compiler-level-testing.md`).
///
/// The "first match wins, in declared order" rule matches the spec's
/// any-order / exactly-once-per-declaration semantics.
#[must_use]
pub fn reconcile_traps(traps: Vec<Trap>, events: &[MetaEvent]) -> Reconciliation {
    let mut traps: Vec<Option<Trap>> = traps.into_iter().map(Some).collect();
    let mut untrapped: Vec<FailedAssert> = Vec::new();

    for failure in failures_in(events) {
        let consumed = traps.iter_mut().find_map(|slot| match slot {
            Some(t) if t.matches(failure) => Some(slot),
            _ => None,
        });
        if let Some(slot) = consumed {
            *slot = None;
        } else {
            untrapped.push(failure.clone());
        }
    }

    Reconciliation {
        untrapped_failures: untrapped,
        unconsumed_traps: traps.into_iter().flatten().collect(),
    }
}

/// Every `FailedAssert` carried by any `TestFailed` event in `events`, in
/// emission order. Multiple `TestFailed` events (one per `test fn`) are
/// flattened — the harness reconciles across the whole stream.
fn failures_in(events: &[MetaEvent]) -> impl Iterator<Item = &FailedAssert> {
    events.iter().flat_map(|e| match e {
        MetaEvent::TestFailed { failed, .. } => failed.as_slice().iter(),
        _ => [].iter(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ck_rt::{ActorId, FailedAssert};
    use ck_span::{BytePos, FileId, Span};

    fn span() -> Span {
        Span::new(FileId(0), BytePos(0), BytePos(0))
    }

    fn test_failed(failed: Vec<FailedAssert>) -> MetaEvent {
        MetaEvent::TestFailed {
            actor: ActorId(1),
            test_name: "t".to_owned(),
            failed,
        }
    }

    fn fa(kind: AssertKind, predicate: &str) -> FailedAssert {
        FailedAssert {
            kind,
            predicate: predicate.to_owned(),
            hint: None,
            site: span(),
        }
    }

    #[test]
    fn empty_inputs_reconcile_cleanly() {
        let r = reconcile_traps(vec![], &[]);
        assert!(r.is_clean());
    }

    #[test]
    fn trap_consumes_matching_guard_violation() {
        let events = vec![test_failed(vec![fa(AssertKind::Guard, "x > 0")])];
        let traps = vec![Trap::AssertViolation {
            predicate_substring: None,
        }];
        let r = reconcile_traps(traps, &events);
        assert!(r.is_clean(), "got: {r:?}");
    }

    #[test]
    fn substring_match_narrows_the_trap() {
        let events = vec![test_failed(vec![fa(AssertKind::Guard, "x > 0")])];
        // Substring matches.
        let r = reconcile_traps(
            vec![Trap::AssertViolation {
                predicate_substring: Some("x >".to_owned()),
            }],
            &events,
        );
        assert!(r.is_clean(), "matching substring should consume: {r:?}");
        // Substring does not match.
        let r = reconcile_traps(
            vec![Trap::AssertViolation {
                predicate_substring: Some("len".to_owned()),
            }],
            &events,
        );
        assert!(!r.is_clean(), "non-matching substring must not consume");
        assert_eq!(r.untrapped_failures.len(), 1);
        assert_eq!(r.unconsumed_traps.len(), 1);
    }

    #[test]
    fn untrapped_failure_surfaces_as_unmatched() {
        let events = vec![test_failed(vec![fa(AssertKind::Guard, "y < 10")])];
        let r = reconcile_traps(vec![], &events);
        assert!(!r.is_clean());
        assert_eq!(r.untrapped_failures.len(), 1);
        assert!(r.unconsumed_traps.is_empty());
    }

    #[test]
    fn unconsumed_trap_surfaces_as_expected_but_unfired() {
        let events = vec![]; // Clean stream — no failures at all.
        let traps = vec![Trap::AssertViolation {
            predicate_substring: None,
        }];
        let r = reconcile_traps(traps, &events);
        assert!(!r.is_clean());
        assert_eq!(r.unconsumed_traps.len(), 1);
    }

    #[test]
    fn first_matching_trap_wins_per_declaration_order() {
        // Two guard violations, both match a bare AssertViolation trap — but
        // the second trap is more specific. With first-match-wins, the bare
        // trap consumes the first failure and the specific trap consumes the
        // second only if both substring matches happen to align. Here we make
        // the second failure ONLY match the second trap, so order matters.
        let events = vec![test_failed(vec![
            fa(AssertKind::Guard, "generic"),
            fa(AssertKind::Guard, "x > 0"),
        ])];
        let traps = vec![
            Trap::AssertViolation {
                predicate_substring: None, // matches anything
            },
            Trap::AssertViolation {
                predicate_substring: Some("x >".to_owned()),
            },
        ];
        let r = reconcile_traps(traps, &events);
        assert!(r.is_clean(), "{r:?}");
    }

    #[test]
    fn soft_failure_does_not_consume_a_guard_trap() {
        let events = vec![test_failed(vec![fa(AssertKind::Soft, "a == b")])];
        let traps = vec![Trap::AssertViolation {
            predicate_substring: None,
        }];
        let r = reconcile_traps(traps, &events);
        assert!(!r.is_clean());
        assert_eq!(r.untrapped_failures.len(), 1, "soft is not a guard");
        assert_eq!(r.unconsumed_traps.len(), 1);
    }
}
