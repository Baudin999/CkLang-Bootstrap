//! **Type seats** — the checker-visible half of the §2a mark channel
//! (`ck_load::desugar` → driver → here; the `ck_lower::lower::seats`
//! discipline, span-keyed and driver-settled).
//!
//! The generated actor routing text (`plan_actor_state.md` §4/§8) must move a
//! message record through the mailbox ring as **its base word** — the one
//! identity surface CkLang does not spell ("the record IS the region", §6).
//! Two generated expressions need the checker's cooperation for it:
//!
//! - the enqueue hand-off `ck_put(m, …)` — `m` is a message-typed parameter
//!   whose value IS its frame base word, seated at `usize` so the copy loop
//!   receives the address;
//! - the dispatch delivery `Receive::receive(c, mp)` — `mp` is the ring
//!   block's payload address (`usize`), seated at the receive row's message
//!   type so the data-last coherence dispatch selects the row and codegen
//!   passes the word as the by-ref record base.
//!
//! Only the load-time desugar marks these spans (each pointing at a `TypeRef`
//! written elsewhere in the SAME generated page — never a name probe), and the
//! driver resolves them through the ordinary [`crate::lift_type_ref`] law. An
//! empty table is every ordinary body, byte-identical to the unseated path.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use ck_span::Span;

use crate::Ty;

/// The driver-settled seat table: expression span → the type it is seated at.
///
/// **R-det** (the same law as this table's `ck_lower` twin,
/// [`SeatFacts`](../../../ck_lower/src/lower/seats.rs)): the map is a
/// `BTreeMap`, not a `HashMap`, because [`Self::seated`]'s fallback **SCANS**
/// it. `Span`'s `Ord` is `(file, start, end)` — source order — so the scan
/// resolves a multi-candidate end anchor to the source-earliest span, the same
/// one in every process. Under a `HashMap` the winner followed `RandomState`'s
/// per-process seed, and the type it picks is emitted: a seat OVERRIDES the
/// checked type of its expression (`check.rs`), which is what selects the
/// `Receive::receive` coherence row for the dispatch delivery. `SeatFacts` was
/// converted for exactly this; this twin was missed by that pass. Probed on the
/// corpus: only `counter` / `counter_inc` / `records_04` seat at all (4 entries
/// each) and every lookup there hits EXACTLY, so no multi-candidate scan fires
/// today — the container change is the lock, not a landed miscompile.
#[derive(Debug, Default, Clone)]
pub struct SeatTypes {
    map: BTreeMap<Span, Ty>,
    /// The generated actor receiver binders (`c` in `c: Foo`), the one kind
    /// of parameter a `with mut` path may be rooted at.
    receivers: BTreeSet<Span>,
}

impl SeatTypes {
    /// An empty table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The shared empty table (the ordinary-body default — e.g. the
    /// `field_defaults` walker, which checks no generated routing text).
    #[must_use]
    pub fn empty() -> &'static Self {
        static EMPTY: OnceLock<SeatTypes> = OnceLock::new();
        EMPTY.get_or_init(Self::new)
    }

    /// Record that the expression at `span` is seated at `ty`.
    pub fn insert(&mut self, span: Span, ty: Ty) {
        self.map.insert(span, ty);
    }

    /// The seated type of the expression at `span`, if marked. Matched
    /// END-anchored (file + end byte) like `ck_lower::SeatFacts`: a CST
    /// value-position node's span may carry LEADING trivia the desugar's byte
    /// range does not, while the end is exact by construction.
    #[must_use]
    pub fn seated(&self, span: Span) -> Option<&Ty> {
        if let Some(ty) = self.map.get(&span) {
            return Some(ty);
        }
        self.map
            .iter()
            .find(|(k, _)| k.file == span.file && k.end == span.end)
            .map(|(_, ty)| ty)
    }

    /// Record that the parameter binder at `span` is an actor receiver.
    pub fn insert_receiver(&mut self, span: Span) {
        self.receivers.insert(span);
    }

    /// Whether the parameter binder at `span` is an actor receiver.
    #[must_use]
    pub fn is_receiver(&self, span: Span) -> bool {
        self.receivers.contains(&span)
    }

    /// Whether the table holds no seats.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

#[cfg(test)]
mod tests {
    //! The **reproducible-emit gate** on [`SeatTypes::seated`]'s end-anchored
    //! fallback scan (owner mandate, 2026-08-10: "the binaries need to be byte
    //! comparable"). A seat OVERRIDES its expression's checked type, so which
    //! candidate the scan picks is emitted; the scan must resolve a tie the same
    //! way in every process.

    use ck_hir::TypeId;
    use ck_span::{BytePos, FileId, Span};

    use super::SeatTypes;
    use crate::Ty;

    /// Candidates sharing one end anchor — the tie the scan has to break.
    const CANDIDATES: u32 = 12;
    /// Fresh tables built in this one process. `RandomState::new` bumps a
    /// thread-local key per construction, so these stand in for many processes;
    /// ONE table has ONE seed and would prove nothing (the fake-gate trap
    /// `reproducible_emit.rs` documents).
    const REBUILDS: usize = 64;

    #[test]
    fn the_end_anchored_scan_breaks_a_tie_the_same_way_under_every_hasher_seed() {
        // `CANDIDATES` seats in one file, all ending at byte 100, each starting
        // earlier than the last and seated at a distinct type. The source-EARLIEST
        // start must win — `Span`'s `Ord` is `(file, start, end)`.
        let end = BytePos(100);
        let earliest = Ty::nominal(TypeId(0), Vec::new());

        for rebuild in 0..REBUILDS {
            let mut seats = SeatTypes::new();
            for i in 0..CANDIDATES {
                let span = Span::new(FileId(0), BytePos(i), end);
                seats.insert(span, Ty::nominal(TypeId(i), Vec::new()));
            }
            // A probe span no seat holds exactly (its start is past every
            // candidate's), so the exact `get` misses and the fallback scan runs —
            // the leading-trivia case the end anchoring exists for.
            let probe = Span::new(FileId(0), BytePos(50), end);
            assert_eq!(
                seats.seated(probe),
                Some(&earliest),
                "rebuild {rebuild}: the end-anchored scan picked a hasher-dependent candidate — \
                 the seated type overrides its expression's checked type and reaches emitted \
                 code, so the map must be a `BTreeMap` and the winner the source-earliest span"
            );
        }
    }
}
