//! The **region-seat facts** the §2a-generated `impl Actor<T>` bodies lower
//! under (`plan_actor_state.md` §5/§6/§8 step 5) — the compiler-sanctioned
//! synthesis channel for the one identity CkLang does not spell in surface
//! text: **the record IS the region**.
//!
//! The desugar (`ck_load`) emits the generated `start`/`stop` bodies as
//! FE-clean CkLang and marks, span-keyed (the `GenericStamps` discipline):
//!
//! - a **seated record literal** — the `let c = Foo { … }` in `start` whose
//!   frame is NOT a fresh `FrameAlloc` but the actor's acquired region base
//!   (the `let region = Floor::mmap(sizeof::<Foo>())` word), so the field
//!   defaults initialize the REGION once and `ActorSpawn::spawn(c)` hands the
//!   region base on as the receiver (records pass by reference — the region
//!   law);
//! - a **release call** — `stop`'s `Floor::munmap(0::usize, sizeof::<Foo>())`
//!   whose FIRST argument is rewritten to the receiver's base word (`c` IS the
//!   region), so the hard kill frees the memory `start` acquired — never the
//!   `0` placeholder (which exists only to keep the emitted text FE-clean).
//!
//! Only the load-time desugar writes these facts, and only for bodies inside a
//! generated `impl Actor<T>` — the sanctioned synthesis site; an empty table
//! is every ordinary body, byte-identical to the pre-seat path.

use std::collections::{HashMap, HashSet};

use ck_hir::LocalId;
use ck_span::Span;

/// The driver-settled seat table for one body (empty for every ordinary body).
#[derive(Debug, Default, Clone)]
pub struct SeatFacts {
    /// Seated record literal: the literal's span → the region binder's local.
    seated: HashMap<Span, LocalId>,
    /// Release call: the call's span → the receiver's local (arg 0 rewrites).
    releases: HashMap<Span, LocalId>,
    /// Supervisor-cell calls: each member span's arg 0 rewrites to the
    /// registry cell's [`crate::floor_ir::ExprKind::CellBase`]
    /// ([`crate::supervisor_cell`]) — the routing slice's registry law.
    cells: HashSet<Span>,
}

impl SeatFacts {
    /// An empty table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Record that the record literal at `span` is seated over `region`.
    pub fn insert_seated(&mut self, span: Span, region: LocalId) {
        self.seated.insert(span, region);
    }

    /// Record that the call at `span` releases the receiver `local` (arg 0).
    pub fn insert_release(&mut self, span: Span, local: LocalId) {
        self.releases.insert(span, local);
    }

    /// Record that the call at `span` takes the Supervisor registry cell's
    /// base as its first argument ([`crate::supervisor_cell`]).
    pub fn insert_cell(&mut self, span: Span) {
        self.cells.insert(span);
    }

    /// The region local the literal at `span` seats over, if marked. Matched
    /// END-anchored (file + end byte): a CST value-position node's span may
    /// carry LEADING trivia the desugar's byte range does not, while the end
    /// (the closing token) is exact by construction.
    #[must_use]
    pub fn seated(&self, span: Span) -> Option<LocalId> {
        Self::end_anchored(&self.seated, span)
    }

    /// The receiver local the release call at `span` frees, if marked.
    /// End-anchored like [`Self::seated`].
    #[must_use]
    pub fn release(&self, span: Span) -> Option<LocalId> {
        Self::end_anchored(&self.releases, span)
    }

    /// Whether the call at `span` is marked to take the Supervisor registry
    /// cell's base as arg 0. End-anchored like [`Self::seated`].
    #[must_use]
    pub fn cell_arg(&self, span: Span) -> bool {
        self.cells.contains(&span)
            || self
                .cells
                .iter()
                .any(|k| k.file == span.file && k.end == span.end)
    }

    fn end_anchored<V: Copy>(map: &HashMap<Span, V>, span: Span) -> Option<V> {
        if let Some(&local) = map.get(&span) {
            return Some(local);
        }
        map.iter()
            .find(|(k, _)| k.file == span.file && k.end == span.end)
            .map(|(_, &local)| local)
    }

    /// Whether the table holds no facts.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.seated.is_empty() && self.releases.is_empty() && self.cells.is_empty()
    }
}
