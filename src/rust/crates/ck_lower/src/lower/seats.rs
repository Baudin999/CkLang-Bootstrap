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
//!   `0` placeholder (which exists only to keep the emitted text FE-clean);
//! - a **const seat** — a generated `0::usize` placeholder standing for a
//!   number the driver settles and surface text cannot spell: a message
//!   record's ABI byte width (`sizeof` is the arena fold and refuses a
//!   String-bearing record) and a provider instance's roster position (owner
//!   ruling #38 — a fact of `Program.ck`, not of this page);
//! - a **placement seat** — the const seat's twin for the one number that is
//!   an ADDRESS rather than a count: a generated `0::usize` placeholder
//!   standing for one declared roster instance's field address inside the
//!   [`crate::program_plex`] (owner ruling #43). Same channel, same
//!   discipline: the desugar writes the placeholder and says WHICH declared
//!   instance it is; the driver folds the record-offset law over the roster
//!   and settles the field's `(offset, plex bytes)` here;
//! - the **provider cell** — which local of THIS body is the actor receiver,
//!   and which operations need it threaded in as the leading argument of their
//!   forwarder (owner ruling #37(b), `ck_load::desugar::forward`).
//!
//! Only the load-time desugar writes these facts, and only for the generated
//! lifecycle bodies (`ck_start` / `stop` / `ck_step`) and the bodies an
//! author's own actor code runs inside; an empty table is every ordinary body,
//! byte-identical to the pre-seat path. (The Supervisor registry base needs no
//! seat: it travels as an ordinary value — `sup` / `c.sup` — no global cell.)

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
/// `consts`) a NUMBER baked into the object.
#[derive(Debug, Default, Clone)]
pub struct SeatFacts {
    /// Seated record literal: the literal's span → the region binder's local.
    seated: BTreeMap<Span, LocalId>,
    /// Release call: the call's span → the receiver's local (arg 0 rewrites).
    releases: BTreeMap<Span, LocalId>,
    /// Const seat: a generated `0::usize` placeholder's span → the number the
    /// driver settled for it (a message record's ABI byte width; a provider
    /// instance's roster position).
    consts: BTreeMap<Span, u32>,
    /// Placement seat: a generated `0::usize` placeholder's span → the
    /// declared roster instance's field inside the program plex.
    plexes: BTreeMap<Span, PlexField>,
    /// This body's actor RECEIVER local, when the desugar marked one — the
    /// `c` a `spawn` / `receive` / `Ops` / `despawn` body runs with in scope.
    ///
    /// It is the cell a stateful provider operation resolves its instance
    /// through: the forwarder takes the caller's own record base and reads the
    /// Supervisor out of its `sup` header word. `None` is a body with no
    /// receiver context, where such a call is refused (**E0508**) before it
    /// ever reaches lowering.
    cell: Option<LocalId>,
    /// The operations whose provider `fn` is an instance FORWARDER, and which
    /// therefore take [`cell`](Self::cell) as their leading argument.
    cell_ops: std::collections::HashSet<ck_hir::OpId>,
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

    /// Record that the placeholder at `span` lowers to the constant `value`.
    pub fn insert_const(&mut self, span: Span, value: u32) {
        self.consts.insert(span, value);
    }

    /// Record that the placeholder at `span` lowers to `field`'s address
    /// inside the program plex.
    pub fn insert_plex(&mut self, span: Span, field: PlexField) {
        self.plexes.insert(span, field);
    }

    /// Record this body's actor receiver local.
    pub fn set_cell(&mut self, local: LocalId) {
        self.cell = Some(local);
    }

    /// Record that `op` dispatches to an instance forwarder.
    pub fn insert_cell_op(&mut self, op: ck_hir::OpId) {
        self.cell_ops.insert(op);
    }

    /// This body's actor receiver local, if the desugar marked one.
    #[must_use]
    pub fn cell(&self) -> Option<LocalId> {
        self.cell
    }

    /// Whether `op` needs the receiver threaded in as its leading argument.
    #[must_use]
    pub fn needs_cell(&self, op: ck_hir::OpId) -> bool {
        self.cell_ops.contains(&op)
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

    /// The constant the placeholder at `span` lowers to, if marked.
    /// End-anchored like [`Self::seated`].
    #[must_use]
    pub fn const_at(&self, span: Span) -> Option<u32> {
        Self::end_anchored(&self.consts, span)
    }

    /// The program-plex field the placeholder at `span` addresses, if marked.
    /// End-anchored like [`Self::seated`].
    #[must_use]
    pub fn plex_at(&self, span: Span) -> Option<PlexField> {
        Self::end_anchored(&self.plexes, span)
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
        self.seated.is_empty()
            && self.releases.is_empty()
            && self.consts.is_empty()
            && self.plexes.is_empty()
            && self.cell.is_none()
            && self.cell_ops.is_empty()
    }
}

/// One declared roster instance AS A FIELD of the program plex
/// ([`crate::program_plex`]) — the two numbers the record-offset law hands the
/// placeholder that stands for its address.
///
/// Both are DERIVED, never asserted: the driver folds the same per-actor Σ
/// `ckc sizes` composes over `Roster::started`'s order, and the running total
/// is [`offset`](Self::offset) while the final total is
/// [`plex_bytes`](Self::plex_bytes) (owner ruling #25 — a hand-written capacity
/// is DET-4's family).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PlexField {
    /// This field's byte offset in the plex: Σ of the sizes of every instance
    /// declared before it.
    pub offset: u32,
    /// The whole plex's byte size: Σ over every declared instance — the
    /// `(symbol, size)` pair's size half for the emitted region.
    pub plex_bytes: u32,
}
