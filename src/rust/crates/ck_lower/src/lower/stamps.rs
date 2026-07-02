//! The driver-settled **monomorphization stamps** the pass consumes (LC6) —
//! the generic-call channel beside [`super::facts`]'s variant channel.
//!
//! A generic `fn` is a closed template (plan.md §5): the DRIVER enumerates
//! each `(fn × concrete type-args)` instantiation reachable from the entry,
//! mints one stamped `FnId` per tuple, and threads this table into
//! [`crate::lower_body_with`] — `ck_lower` must not depend on `ck_resolve` /
//! the interner, so it only *reads* the table. The pass then retargets each
//! generic call's callee `Ref` from the template's `FnId` to its stamp's,
//! keyed by the callee's source span (globally unique in the closure, the
//! same key discipline as [`super::VariantFacts`]'s arm heads).
//!
//! An empty table is the honest default: a generic callee that lowers
//! unstamped keeps the template's `FnId`, and the driver's discovery rejects
//! the template with a real error (never a polymorphic runtime value).

use std::collections::HashMap;

use ck_hir::FnId;
use ck_span::Span;

/// The driver-settled stamp table for one body: each generic call's callee
/// span mapped to the monomorphized copy the call must target.
#[derive(Debug, Default, Clone)]
pub struct GenericStamps {
    by_callee_span: HashMap<Span, FnId>,
}

impl GenericStamps {
    /// An empty table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Record that the generic call whose callee `Ref` occupies `span`
    /// targets the stamped copy `stamped`.
    pub fn insert(&mut self, span: Span, stamped: FnId) {
        self.by_callee_span.insert(span, stamped);
    }

    /// The stamped callee for the call whose callee `Ref` occupies `span`,
    /// if the driver enumerated one.
    #[must_use]
    pub fn lookup(&self, span: Span) -> Option<FnId> {
        self.by_callee_span.get(&span).copied()
    }

    /// Whether the table holds no stamps.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_callee_span.is_empty()
    }
}
