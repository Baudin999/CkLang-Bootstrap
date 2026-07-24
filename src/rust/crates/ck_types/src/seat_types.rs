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

use std::collections::HashMap;
use std::sync::OnceLock;

use ck_span::Span;

use crate::Ty;

/// The driver-settled seat table: expression span → the type it is seated at.
#[derive(Debug, Default, Clone)]
pub struct SeatTypes {
    map: HashMap<Span, Ty>,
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

    /// Whether the table holds no seats.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}
