//! The **region-seat facts** the §2a-generated `impl Actor<T>` bodies lower
//! under (`plan_actor_state.md` §5/§6/§8 step 5) — the compiler-sanctioned
//! synthesis channel for the one identity CkLang does not spell in surface
//! text: **the record IS the region**.
//!
//! The desugar (`ck_load`) emits the generated `start`/`stop` bodies as
//! FE-clean CkLang and marks, span-keyed (the `GenericStamps` discipline):
//!
//! - a **seated record literal** — the `let c = Foo { … }` in `ck_start` whose
//!   frame is NOT a fresh `FrameAlloc` but the actor's acquired region base
//!   (the `let region = Floor::mmap(sizeof::<Foo>())` word), so the field
//!   defaults initialize the REGION once and `ActorSpawn::spawn(c)` hands the
//!   region base on as the receiver (records pass by reference — the region
//!   law);
//! - a **release call** — `stop`'s `Floor::munmap(0::usize, sizeof::<Foo>())`
//!   whose FIRST argument is rewritten to the receiver's base word (`c` IS the
//!   region), so the hard kill frees the memory `ck_start` acquired — never the
//!   `0` placeholder (which exists only to keep the emitted text FE-clean).
//!
//! Only the load-time desugar writes these facts, and only for the generated
//! lifecycle bodies (`ck_start` / `stop` / `ck_step`); an empty table is every
//! ordinary body, byte-identical to the pre-seat path. (The Supervisor registry
//! base needs no seat: it travels as an ordinary value — `sup` / `c.sup` — no
//! global cell.)

use std::collections::BTreeMap;

use ck_hir::LocalId;
use ck_span::Span;

/// The driver-settled seat table for one body (empty for every ordinary body).
///
/// **R-det:** the three maps are `BTreeMap`s, not `HashMap`s, because
/// [`Self::end_anchored`]'s fallback SCANS them. `Span`'s `Ord` is
/// `(file, start, end)` — source order — so the scan resolves a multi-candidate
/// end anchor to the source-earliest span, the same one on every run. Under a
/// `HashMap` the winner followed `RandomState`'s per-process seed, and the value
/// it picks is emitted: a seated region local, a rewritten receiver, or (in
/// `widths`) a message-block sizing CONSTANT baked into the object.
#[derive(Debug, Default, Clone)]
pub struct SeatFacts {
    /// Seated record literal: the literal's span → the region binder's local.
    seated: BTreeMap<Span, LocalId>,
    /// Release call: the call's span → the receiver's local (arg 0 rewrites).
    releases: BTreeMap<Span, LocalId>,
    /// Width seat: a generated `0::usize` placeholder's span → the message
    /// record's ABI byte width (driver-resolved off the shared layout row) —
    /// the routing text's block sizing, the one number surface text cannot
    /// spell (`sizeof` is the arena fold and refuses String-bearing records).
    widths: BTreeMap<Span, u32>,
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

    /// Record that the placeholder at `span` lowers to the constant `width`.
    pub fn insert_width(&mut self, span: Span, width: u32) {
        self.widths.insert(span, width);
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

    /// The constant width the placeholder at `span` lowers to, if marked.
    /// End-anchored like [`Self::seated`].
    #[must_use]
    pub fn width(&self, span: Span) -> Option<u32> {
        Self::end_anchored(&self.widths, span)
    }

    fn end_anchored<V: Copy>(map: &BTreeMap<Span, V>, span: Span) -> Option<V> {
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
        self.seated.is_empty() && self.releases.is_empty() && self.widths.is_empty()
    }
}
