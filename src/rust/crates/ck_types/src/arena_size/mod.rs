//! FS5.0 — compile-time per-actor arena-size **calculation** (the composition
//! core + function-frame sizing).
//!
//! The compiler computes each actor's required arena size ahead of time from its
//! reachable **bounded** types, per the locked model in
//! `docs/impl/memory-model/arenas.md` (§"Arena size is computed by the compiler",
//! §"Three nested bounded regions"). FS5's `--mem` flag (a *later* slice) surfaces
//! this and validates it against the runtime-measured `ArenaHighWater`; this slice
//! only lands the reusable, correctness-critical calculation.
//!
//! # The composition rules (LOCKED — implemented here, not redesigned)
//!
//! Bounds compose recursively:
//!
//! - a **record**'s size is the **Σ** of its fields' sizes;
//! - a **variant / `data`**'s size is the **max** of its cases' sizes **+ one tag
//!   word** (max, never sum — the cases share one region);
//! - a **bounded `List<T, N>`** is its declared descriptor **+ `N × stride(T)`**;
//! - **scalars** are fixed widths (the leaf repr's `(float, size)` byte width).
//!
//! # Width reconciliation with codegen
//!
//! The widths agree with the crossing layouts
//! `ck_driver::compile::record_abi` resolves (`ValueRepr` / `RecordLayout`, the
//! static-frame writer's table) because they are read off the **same
//! declaration**: `Int` is one `i64` word (8), a bare variant is its
//! discriminant tag word (8), and a `String<N>` / `List<T, N>` value is the
//! `(position, len)` descriptor `Types.ck` declares for both — resolved here by
//! [`TypeLayout::newtype_rep`] and there by `resolve_newtype_rep`, one table,
//! no constant on either side. Codegen's layout measures the **inline frame
//! slot**; this calculation measures the **total arena footprint**, so for a
//! `List<T, N>` it *adds* the `N × stride(T)` element buffer that lives out of
//! line — the two agree on the inline descriptor and differ only by that
//! buffer, by design.
//!
//! Sub-word primitives (`Bool` = 1, `U16` = 2, `I32` / `Char` = 4) are their
//! natural byte widths; codegen does not yet lay these out, and when it does the
//! inter-field alignment must be reconciled (a ratchet point — see
//! the leaf repr's byte width). No inter-field
//! padding is modelled today because every
//! codegen-supported field width is an 8-byte multiple, so contiguous == aligned.
//!
//! Reading the declaration instead of writing the number down twice is the
//! whole of that agreement, and it was not always so: a `LIST_HANDLE_BYTES = 8`
//! constant here outlived `ValueRepr::ListPtr` — the repr deleted when the
//! descriptor law landed, because a list value is two words, not a buffer
//! pointer. Its doc comment went on citing a `FieldRepr::ListPtr` that no enum
//! in the workspace has ever had, while `record_abi` read the declaration and
//! gave the same field 16 bytes. Every `List` was under-counted by one word,
//! everywhere it was sized, until the constant was retired in favour of
//! [`TypeLayout::newtype_rep`]. A per-type width constant is a second answer to
//! a question the declaration already settles, and the second answer is the one
//! that goes stale.
//!
//! # Honesty over a number
//!
//! A type with **no static bound** — a bare `String` (unbounded content), a
//! `List<T>` without an `N`, an unresolved / generic / opaque type — has **no
//! calculable size**. It is **never** given a fabricated number: the result
//! separates the [`TypeSize::bounded_bytes`] (the fixed frame part that *is*
//! known) from a list of [`UnboundedComponent`]s naming exactly what is not
//! bounded and why. An actor using a bare `String` reports its bounded part **and**
//! an `unbounded: <field>: String` entry.
//!
//! # Region model + FS5.1 seams
//!
//! [`arena_size`] assembles `state region + call stack + mailbox`. This slice
//! (FS5.0) computes the **state region** (Σ of the actor's state-field sizes) and
//! the **call-stack frame bytes** (Σ of a reachable non-recursive call chain's
//! frame sizes; a frame is Σ of its locals). The remaining factors are exposed as
//! **named, documented fields** so FS5.1 fills them without reshaping the API:
//!
//! - [`CallStack::recursion_depth`] defaults to `1` (no recursion is declared in
//!   the current front-end); FS5.1 fills a declared depth bound. The stack region
//!   is `frame_bytes × recursion_depth`.
//! - [`Mailbox::terms`] defaults to EMPTY ([`arena_size`]'s honest zero for a
//!   receive-less actor: the size law is `Σ over receive fns`, and zero terms
//!   is zero bytes). The driver query fills one term per `receive` fn from the
//!   §2a desugar's own rows ([`Mailbox::from_terms`],
//!   [`arena_size_with_mailbox`]) — the declared `concurrency N` and that
//!   receive's own message width, never a constant kept here.
//!
//! FS5.1 also owns free-variable / closure-capture sizing and the *deepest*-chain
//! call-graph traversal (FS5.0 sums the chain the caller supplies).

use ck_hir::TypeId;

use crate::{ConstValue, Ty};

#[cfg(test)]
mod tests;

mod frame;
pub use frame::{FrameLayout, FrameSlot, frame_layout};

mod assembly;
pub use assembly::{
    CallGraph, CallNode, assemble_arena, capture_size, deepest_chain, deepest_chain_depth,
    deepest_chain_rec, trail_depth,
};

mod interner_layout;
pub use interner_layout::InternerLayout;

/// One machine word — an `i64` or a pointer (`Int`, a variant tag, a list buffer
/// handle). Matches `ck_codegen::record`'s 8-byte field words.
const WORD: u64 = 8;

/// A tagged union's / variant's discriminant word (the "+ tag" in
/// `max(cases) + tag`). One `i64`, matching `ValueRepr::Variant`.
const TAG_BYTES: u64 = WORD;

/// Why a component of a type has no calculable size (the honesty record).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnboundedReason {
    /// A bare `String`: the `(ptr, len)` handle is fixed, but the character
    /// content is unbounded.
    StringContent,
    /// A `List<T>` written without a static `N` bound.
    ListWithoutBound,
    /// A `data` variant with a **named** payload (`Auth { reason, attempts }`):
    /// the front-end does not yet collect named-payload field types, so the
    /// variant is not sizable. FS-follow-up seam — reported, never guessed.
    NamedPayloadVariant,
    /// An unresolved / fail-soft (`Ty::Unknown`) type — cannot be sized.
    UnknownType,
    /// An un-instantiated generic parameter (`Ty::Var`). A monomorphized use
    /// site resolves it; at the type level it has no size.
    GenericParam,
    /// An opaque value with no static layout: a function value (`Fn`) or the
    /// `Error` existential (any composing type).
    Opaque,
    /// A recursive type with no declared depth bound (a record that reaches
    /// itself through its fields). Sizing would not terminate; FS5.1 owns
    /// declared recursion-depth bounds.
    Recursive,
    /// An arena allocation whose value **type is not available** — the run path
    /// lowers bodies with an empty [`crate::TypeckResults`], so a Floor IR
    /// allocation node (a record / list / `String` concat) carries no computed
    /// type to size (FS5.1 body-allocation analysis). Reported, never guessed:
    /// the size is knowable only once the typed pipeline populates the node's
    /// type. This is the *conservative* direction — an unprovable allocation is
    /// surfaced as unbounded rather than silently assumed to fit.
    UntypedAllocation,
    /// A function body the lowering pass **refused**, so its arena allocation
    /// sites were never enumerated at all. Distinct from
    /// [`Self::UntypedAllocation`], which is a site that WAS found and could
    /// not be priced: here nothing was found, and reporting `0` would claim the
    /// body allocates nothing. The same conservative direction, one level up.
    UnlowerableBody,
    /// A **call edge the graph cannot see**: a body holds a `FuncAddr` /
    /// `CallIndirect` whose target set the producer did not enumerate, so the
    /// deepest chain through it is not a chain anything walked. Ruling #46 (2)'s
    /// binding condition — *"a capacity over a graph with invisible edges is a
    /// magic number wearing a derivation"* — so the fold fails CLOSED here:
    /// unbounded with this reason, never a guessed edge and never a silently
    /// shorter chain. The one reason that defeats a frame COUNT as well as a
    /// byte total ([`UnboundedReason::affects_depth`]).
    IndirectTargetUnknown,
}

impl UnboundedReason {
    /// Whether this reason defeats a **call-depth** fold, not merely a byte
    /// fold.
    ///
    /// Every other reason here is about how many BYTES a value occupies, and a
    /// value of unknown width does not make a call chain one activation longer
    /// — [`deepest_chain_depth`](crate::deepest_chain_depth) counts frames, so
    /// an unbounded `String` is irrelevant to it. Exactly one reason is about
    /// the *shape of the graph* rather than the size of a value:
    /// [`Self::IndirectTargetUnknown`], an edge the walk could not follow. A
    /// chain fold in frames reports that one and no other, so an honest count
    /// is never poisoned by a reason that is not about counting.
    #[must_use]
    pub const fn affects_depth(self) -> bool {
        matches!(self, Self::IndirectTargetUnknown)
    }
}

/// One component of a type that has no calculable size, with the path that
/// reaches it (e.g. `"inner.name"`) and a human-readable type label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnboundedComponent {
    /// The field / element path from the sized root to this component. Empty for
    /// the root itself.
    pub path: String,
    /// A human-readable label for the unbounded type (e.g. `"String"`).
    pub ty: String,
    /// Why this component is unbounded.
    pub reason: UnboundedReason,
}

/// The size of a single type: its bounded byte total plus every unbounded
/// component reached under it. Bounded exactly when [`Self::is_bounded`].
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct TypeSize {
    /// The fixed, statically-known byte total (the part that *is* calculable).
    pub bounded_bytes: u64,
    /// Every component with no static bound, in reach order. Empty ⇒ fully
    /// bounded.
    pub unbounded: Vec<UnboundedComponent>,
}

impl TypeSize {
    /// A fully-bounded size of exactly `bytes`.
    #[must_use]
    fn bounded(bytes: u64) -> Self {
        Self {
            bounded_bytes: bytes,
            unbounded: Vec::new(),
        }
    }

    /// Whether this type is fully bounded (no unbounded components).
    #[must_use]
    pub fn is_bounded(&self) -> bool {
        self.unbounded.is_empty()
    }

    /// Add another size into this one: sum the bounded bytes (saturating) and
    /// take on its unbounded components. `pub` so the FS5.1 body-allocation
    /// analysis (in `ck_lower`, which owns the Floor IR walk) can fold each
    /// allocation's [`type_size`] into a frame footprint without re-implementing
    /// the saturating-sum + unbounded-union rule.
    pub fn combine(&mut self, other: TypeSize) {
        self.bounded_bytes = self.bounded_bytes.saturating_add(other.bounded_bytes);
        self.unbounded.extend(other.unbounded);
    }

    /// A zero-bounded size carrying a single unbounded component — the honest
    /// "this allocates but cannot be sized" record. `pub` for the FS5.1
    /// body-allocation analysis (an untyped allocation on the run path) and the
    /// capture / call-graph plumbing here.
    #[must_use]
    pub fn unbounded_component(path: &str, ty: &str, reason: UnboundedReason) -> Self {
        unsizable(path, ty, reason)
    }
}

/// The call-stack region: the reachable call chain's frame bytes multiplied by
/// the recursion-depth bound.
///
/// FS5.0 computes [`Self::frame_bytes`] (Σ of a reachable non-recursive chain's
/// frame sizes) and leaves [`Self::recursion_depth`] at `1` (the current
/// front-end declares no recursion). FS5.1 fills a declared depth bound; the
/// region is [`Self::bytes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallStack {
    /// The summed frame bytes of the reachable call chain (one frame = Σ locals).
    pub frame_bytes: u64,
    /// The recursion-depth multiplier. `1` today (no declared recursion); FS5.1
    /// fills a declared bound.
    pub recursion_depth: u64,
}

impl CallStack {
    /// The call-stack region's byte total: `frame_bytes × recursion_depth`.
    #[must_use]
    pub const fn bytes(&self) -> u64 {
        self.frame_bytes.saturating_mul(self.recursion_depth)
    }
}

/// The mailbox region: **one mailbox per `receive` fn** (owner decision D1),
/// each `Slots.ck`'s two-word (16-byte) header plus `concurrency × message_size`
/// for its own slots. The region is the Σ over the actor's receive set — the
/// size law of `CLAUDE.md` · the actor model, made literal:
///
/// ```text
/// actor_size = 24 (id + sup + tick) + sizeof(state)
///            + Σ over receive fns of ( 16 + N × (stamp + sizeof M) )
/// ```
///
/// Filled from the §2a desugar's own rows (`ck_load::MailboxSpec`, one per
/// receive slot) via [`Self::from_terms`]: the block count is the
/// `concurrency N` the author wrote and the generated `ck_mbb_i()` was written
/// with, and the width is the driver-resolved width seat that feeds the
/// generated `ck_blk_i()`. Neither number is re-derived here, and neither has a
/// second copy anywhere — that is the point.
///
/// Empty (the honest zero) for a receive-less actor: the size law reserves
/// `Σ over receive fns`, and zero terms is zero bytes — today's desugar emits
/// no mailbox text at all for one (`plan_actor_state.md` §2a).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mailbox {
    /// One term per `receive` fn, in the order the actor declared them —
    /// which is also the order they are laid out behind the state record.
    pub terms: Vec<MailboxTerm>,
}

/// One `receive` fn's mailbox: the Σ's term, kept as NAMED FACTORS rather than
/// a black-box byte count so a per-mailbox report can state what it is made of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailboxTerm {
    /// The message type this mailbox is typed to, as the expansion writes it
    /// (`CounterMessage::Inc`) — the label the per-mailbox report names.
    pub message: String,
    /// The slot count: this receive's declared `concurrency N` (4 when the
    /// slot wrote no clause).
    pub concurrency: u64,
    /// One slot's byte width: the 8-byte arrival stamp plus THIS message's ABI
    /// width — never padded to the actor's widest message.
    pub message_size: u64,
}

impl MailboxTerm {
    /// This mailbox's bytes: its own header plus `concurrency × message_size`.
    #[must_use]
    pub const fn bytes(&self) -> u64 {
        Mailbox::HEADER_BYTES.saturating_add(self.concurrency.saturating_mul(self.message_size))
    }
}

impl Mailbox {
    /// `Slots.ck`'s fixed per-mailbox header — two words (`capacity`,
    /// `slot_size`), documented at `Slots.ck`'s top (`fn install`). The FIFO
    /// ring's five-word header is gone with the cursors: a slot array needs no
    /// read cursor, no write cursor and no live count.
    const HEADER_BYTES: u64 = 16;

    /// The 8-byte arrival stamp every slot carries ahead of its message
    /// payload (`ck_blk_i()`'s `8 + w`). It REPLACES the dispatch tag the
    /// shared ring needed — a mailbox holds one message type, so there is
    /// nothing to tag.
    const STAMP_BYTES: u64 = WORD;

    /// The [`Mailbox`] for one actor's receive set, from the desugar's own
    /// `(message, concurrency)` rows paired with the driver-resolved ABI byte
    /// width of each message type
    /// (`ck_driver::compile::seat_resolve::resolve_desugar_seats` — the SAME
    /// widths the generated `ck_blk_i()` computes, read off the width-seat mark
    /// channel rather than re-derived). Empty rows are the honest zero.
    #[must_use]
    pub fn from_terms(rows: impl IntoIterator<Item = (String, u64, u64)>) -> Self {
        Self {
            terms: rows
                .into_iter()
                .map(|(message, concurrency, width)| MailboxTerm {
                    message,
                    concurrency,
                    message_size: Self::STAMP_BYTES.saturating_add(width),
                })
                .collect(),
        }
    }

    /// The mailbox region's byte total: Σ over the receive set.
    #[must_use]
    pub fn bytes(&self) -> u64 {
        self.terms
            .iter()
            .fold(0u64, |acc, t| acc.saturating_add(t.bytes()))
    }
}

/// A per-actor arena size: `state region + call stack + mailbox`, with the
/// bounded/unbounded split and every region a named factor.
///
/// `bounded_bytes()` is the sum of the three regions; `is_bounded()` is true only
/// when no [`UnboundedComponent`] was found. The **reconcile invariant** (see
/// `docs/impl/memory-model/arenas.md`): for a *fully-bounded* actor,
/// `bounded_bytes() ≥` the runtime-measured `ArenaHighWater`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArenaSize {
    /// The state region: Σ of the actor's persistent (state-field) sizes.
    pub state_bytes: u64,
    /// The call-stack region (frame × recursion depth).
    pub call_stack: CallStack,
    /// The mailbox region (max messages × message size).
    pub mailbox: Mailbox,
    /// Every unbounded component across all regions (path-prefixed by region).
    pub unbounded: Vec<UnboundedComponent>,
}

impl ArenaSize {
    /// The total bounded arena bytes: `state + call_stack + mailbox`.
    #[must_use]
    pub fn bounded_bytes(&self) -> u64 {
        self.state_bytes
            .saturating_add(self.call_stack.bytes())
            .saturating_add(self.mailbox.bytes())
    }

    /// Whether the whole actor is fully bounded (no unbounded components).
    #[must_use]
    pub fn is_bounded(&self) -> bool {
        self.unbounded.is_empty()
    }
}

/// The type-layout facts the size calculation reads. Backed by the interner + the
/// type-stage tables in [`InternerLayout`]; a hand-rolled implementation drives
/// the exhaustive unit tests. Keeping the calculation behind this trait is what
/// makes it exactly testable without building CST/interner state.
pub trait TypeLayout {
    /// Whether `id` is the built-in bounded `List` type.
    fn is_list(&self, id: TypeId) -> bool;

    /// The declared payload arity of a `data` variant (`Some(T)` ⇒ 1, `None` ⇒
    /// 0, `Auth { a, b }` ⇒ 2), or `None` when `id` is not a variant.
    fn variant_arity(&self, id: TypeId) -> Option<usize>;

    /// The **positional** payload types of a variant, instantiated with `args`
    /// (the variant nominal's type arguments). Length equals the arity for a
    /// positional variant; empty for a payload-free or a named-payload variant.
    fn variant_payload(&self, id: TypeId, args: &[Ty]) -> Vec<Ty>;

    /// A record's fields as `(name, type)` in declaration order. Empty when `id`
    /// is not a record or has no fields.
    fn record_fields(&self, id: TypeId) -> Vec<(String, Ty)>;

    /// Whether `id` was declared as a **record** (a field-bearing shape), *even
    /// when it has zero fields*. This is the distinguisher that keeps the
    /// [`Calc::walk_nominal`] fallback honest: a legitimately-empty record sizes
    /// to `0` bytes, but an unrecognised (opaque) nominal — a `newtype`, a
    /// `type` alias, or any resolved-but-not-record type — must be reported
    /// **unbounded** rather than given a fabricated `0`. `record_fields` alone
    /// cannot tell the two apart (both yield an empty list).
    fn is_record(&self, id: TypeId) -> bool;

    /// A human-readable name for `id` (for unbounded-component labels).
    fn type_name(&self, id: TypeId) -> String;

    /// Whether `id` is the well-known `String` `newtype`. This asks ONE thing:
    /// does a value of this type point at **content stored elsewhere** in the
    /// region, so that the descriptor bounds the handle and the bytes stay
    /// unbounded? Recognized by the well-known id (`plan_values_02.md` §5),
    /// never a name. The *width* is not part of this question — it is read off
    /// the declaration like every other `newtype`'s — and neither is
    /// `EmptyString`, which spells the same descriptor and owns no content, so
    /// the size path no longer has to recognize it at all.
    fn is_string(&self, id: TypeId) -> bool;

    /// A `newtype`'s **declared representation** components as `(name, type)`
    /// in declaration order — `Types.ck`'s
    /// `newtype String<size: Size> = (| position: usize, len: usize |)`, the
    /// byte-identical `newtype List<T, size: Size> = (| … |)` one line below it,
    /// the byte-identical `newtype EmptyString = (| … |)` one line above it, and
    /// `newtype Geo = (| lat: f64, lon: f64 |)`. Empty when `id` declares no
    /// representation (a record, a `data`, a bare `newtype` like `Map`/`Set`, a
    /// scalar `newtype` whose one word `leaf_width` already carries).
    ///
    /// This is the ONE declaration-read law for a descriptor's width, the same
    /// table `ck_driver::compile::record_abi::resolve_newtype_rep` builds the
    /// crossing `RecordLayout` from. Neither `String` nor `List` has a byte
    /// constant here: a per-type constant is a second answer to a question the
    /// declaration already settles, and the two drifted apart the moment the
    /// descriptor law landed.
    fn newtype_rep(&self, id: TypeId) -> Vec<(String, Ty)>;

    /// The byte width of `id` if it is a declared **scalar leaf** (`Floor.ck`
    /// `{ size, signed, float }`), read off its registered repr — the generic
    /// `(float, size)` width law, never a name. `None` for a non-leaf.
    fn leaf_width(&self, id: TypeId) -> Option<u64>;
}

/// Compute the [`TypeSize`] of one type under `layout` (the composition core).
#[must_use]
pub fn type_size(ty: &Ty, layout: &impl TypeLayout) -> TypeSize {
    let mut calc = Calc {
        layout,
        stack: Vec::new(),
    };
    calc.walk("", ty)
}

/// Compute a function **frame**'s size: Σ of its locals' sizes. A frame's slots
/// are freed on return (`docs/impl/memory-model/arenas.md` — "return is the
/// free"); this is the transient layout of one in-flight call.
///
/// The **total of [`frame_layout`]**, and nothing else: the size and the offsets
/// are one running Σ, so a caller that wants only the number cannot get a
/// different answer than a caller that wants the placement.
#[must_use]
pub fn frame_size(locals: &[Ty], layout: &impl TypeLayout) -> TypeSize {
    frame::frame_layout(locals, layout).size
}

/// [`arena_size`] with the mailbox region set to a caller-supplied
/// [`Mailbox`] instead of the honest [`Mailbox::default`] zero — the seam the
/// `ckc sizes` / `--mem` driver queries use once they have resolved the entry
/// actor's real per-receive mailbox shape ([`Mailbox::from_terms`]), so the
/// state/call-stack fold is computed exactly once and only the mailbox factor
/// differs.
#[must_use]
pub fn arena_size_with_mailbox(
    state_fields: &[Ty],
    call_chain: &[Vec<Ty>],
    mailbox: Mailbox,
    layout: &impl TypeLayout,
) -> ArenaSize {
    let mut arena = arena_size(state_fields, call_chain, layout);
    arena.mailbox = mailbox;
    arena
}

/// Assemble a per-actor [`ArenaSize`] from the actor's `state_fields` and a
/// reachable, non-recursive `call_chain` (each entry the locals of one frame,
/// deepest-first — FS5.0 sums the supplied chain; FS5.1 owns finding the deepest
/// chain in the call graph). `recursion_depth` is `1` and the mailbox is the
/// honest [`Mailbox::default`] zero; both are named factors a caller fills —
/// [`arena_size_with_mailbox`] is the mailbox-filling sibling.
#[must_use]
pub fn arena_size(
    state_fields: &[Ty],
    call_chain: &[Vec<Ty>],
    layout: &impl TypeLayout,
) -> ArenaSize {
    let mut unbounded = Vec::new();

    let mut state_bytes = 0u64;
    for (i, ty) in state_fields.iter().enumerate() {
        let mut s = type_size(ty, layout);
        state_bytes = state_bytes.saturating_add(s.bounded_bytes);
        prefix_paths(&mut s.unbounded, &format!("state.{i}"));
        unbounded.extend(s.unbounded);
    }

    let mut frame_bytes = 0u64;
    for (i, frame) in call_chain.iter().enumerate() {
        let mut f = frame_size(frame, layout);
        frame_bytes = frame_bytes.saturating_add(f.bounded_bytes);
        prefix_paths(&mut f.unbounded, &format!("stack.{i}"));
        unbounded.extend(f.unbounded);
    }

    ArenaSize {
        state_bytes,
        call_stack: CallStack {
            frame_bytes,
            recursion_depth: 1,
        },
        mailbox: Mailbox::default(),
        unbounded,
    }
}

/// Prefix every component path with `prefix` (`"x"` + `"a.b"` ⇒ `"x.a.b"`; an
/// empty child path becomes just `prefix`).
fn prefix_paths(components: &mut [UnboundedComponent], prefix: &str) {
    for c in components {
        c.path = join_path(prefix, &c.path);
    }
}

/// Join two path segments with `.`, dropping an empty side.
fn join_path(head: &str, tail: &str) -> String {
    match (head.is_empty(), tail.is_empty()) {
        (true, _) => tail.to_owned(),
        (_, true) => head.to_owned(),
        _ => format!("{head}.{tail}"),
    }
}

/// The recursive size walker. `stack` holds the nominal ids currently being
/// expanded so a self-referential type is detected (and reported unbounded)
/// rather than recursing forever.
struct Calc<'a, L: TypeLayout> {
    layout: &'a L,
    stack: Vec<TypeId>,
}

impl<L: TypeLayout> Calc<'_, L> {
    /// Size `ty`, tagging any unbounded component with `path`.
    fn walk(&mut self, path: &str, ty: &Ty) -> TypeSize {
        match ty {
            // Zero-size types: the one-value `Unit` and the uninhabited `Nothing`
            // carry no data. A compile-time value argument is not stored.
            Ty::Unit | Ty::Nothing | Ty::Value { .. } => TypeSize::default(),
            Ty::Var(_) => unsizable(path, "?", UnboundedReason::GenericParam),
            Ty::Unknown => unsizable(path, "_", UnboundedReason::UnknownType),
            Ty::Fn { .. } => unsizable(path, "Fn", UnboundedReason::Opaque),
            Ty::Existential(_) => unsizable(path, "Error", UnboundedReason::Opaque),
            // An actor reference is a runtime handle whose storage story is
            // MA4's (nothing constructs one yet) — honestly opaque, not a guess.
            Ty::Union(members) => self.walk_union(path, members),
            Ty::Tuple(components) => self.walk_tuple(path, components),
            // A named tuple is the same contiguous **product** as an unnamed
            // one — the labels are cosmetic to layout — so it sizes as the Σ of
            // its components, keyed on the label for the unbounded-path report.
            Ty::NamedTuple(components) => self.walk_named_tuple(path, components),
            // A **scalar leaf** nominal is its repr's fixed machine width;
            // every other nominal dispatches on the layout facts, and a
            // `newtype` that spells a representation is sized off THAT
            // declaration ([`Self::walk_nominal`]) — no type is named here.
            Ty::Nominal { id, args } => match self.layout.leaf_width(*id) {
                Some(width) => TypeSize::bounded(width),
                None => self.walk_nominal(path, *id, args),
            },
        }
    }

    /// A structural tuple is a **product**: its size is the Σ of its components'
    /// sizes (contrast [`Self::walk_union`], which takes the max — a union's
    /// cases share one region, a tuple's components are contiguous, like a
    /// record's fields). Any unbounded component surfaces.
    fn walk_tuple(&mut self, path: &str, components: &[Ty]) -> TypeSize {
        let mut out = TypeSize::default();
        for (i, c) in components.iter().enumerate() {
            let child = join_path(path, &format!("{i}"));
            out.combine(self.walk(&child, c));
        }
        out
    }

    /// A **named** tuple is the same contiguous product as [`Self::walk_tuple`]
    /// — the labels are cosmetic to layout — so the size is the Σ of its
    /// components' sizes. The unbounded-path breadcrumb keys positionally (the
    /// layout facts carry no name resolver, and the label does not change the
    /// size), matching the positional `Ty::Tuple` walk.
    fn walk_named_tuple(&mut self, path: &str, components: &[(ck_hir::Symbol, Ty)]) -> TypeSize {
        let mut out = TypeSize::default();
        for (i, (_, c)) in components.iter().enumerate() {
            let child = join_path(path, &format!("{i}"));
            out.combine(self.walk(&child, c));
        }
        out
    }

    /// A tagged union: one tag word + the **max** of the members' payload sizes
    /// (never the sum — the cases share the region). Every member's unbounded
    /// components surface (any unbounded member ⇒ the union is unbounded).
    fn walk_union(&mut self, path: &str, members: &[Ty]) -> TypeSize {
        let mut out = TypeSize::bounded(TAG_BYTES);
        let mut max_payload = 0u64;
        for m in members {
            let sub = self.walk_member(path, m);
            max_payload = max_payload.max(sub.bounded_bytes);
            out.unbounded.extend(sub.unbounded);
        }
        out.bounded_bytes = out.bounded_bytes.saturating_add(max_payload);
        out
    }

    /// Size one union member in **payload mode**: a variant member contributes
    /// only its payload (the union already counts the shared tag); any other
    /// member (a plain record, a scalar) contributes its full size.
    fn walk_member(&mut self, path: &str, ty: &Ty) -> TypeSize {
        if let Ty::Nominal { id, args } = ty
            && let Some(arity) = self.layout.variant_arity(*id)
        {
            return self.walk_variant_payload(path, *id, args, arity);
        }
        self.walk(path, ty)
    }

    /// A nominal type: a bounded `List`, a standalone `data` variant value, a
    /// record, a **`newtype` that spells a representation**, or an **opaque**
    /// nominal — dispatched on the layout facts.
    ///
    /// The descriptor arm is the ONE declaration-read law, applied to every
    /// `newtype` rather than to the three the compiler happens to know by id:
    /// `String`, `List` and `EmptyString` all spell
    /// `(| position: usize, len: usize |)` and are 16 bytes for that reason, and
    /// `Geo`'s `(| lat: f64, lon: f64 |)` is 16 bytes for the same reason with
    /// different slots. Before it, only the well-known ids reached
    /// [`Self::descriptor_size`] and every other rep-bearing `newtype` fell to
    /// the opaque arm below — which is how `Geo` reported unbounded while
    /// `record_abi` gave it a 16-byte flat layout.
    ///
    /// The final arm is the honesty guard (adversarial-review Finding 1): a
    /// nominal that is not a list, not a variant, not a **declared record**, and
    /// spells no representation (a bare `newtype` like `Map`/`Set`, a `type`
    /// alias, a `data` parent, or any unrecognised resolved type) has no
    /// calculable layout here. It is reported [`UnboundedReason::Opaque`] —
    /// never sized to a fabricated `0`, which would silently under-count the
    /// arena. A declared record with zero fields still legitimately sizes to `0`
    /// via [`Self::walk_record`].
    fn walk_nominal(&mut self, path: &str, id: TypeId, args: &[Ty]) -> TypeSize {
        if self.layout.is_list(id) {
            return self.walk_list(path, id, args);
        }
        if let Some(arity) = self.layout.variant_arity(id) {
            // A standalone variant value carries its own tag word + payload.
            let mut out = TypeSize::bounded(TAG_BYTES);
            out.combine(self.walk_variant_payload(path, id, args, arity));
            return out;
        }
        if self.layout.is_record(id) {
            return self.walk_record(path, id);
        }
        if let Some(mut descriptor) = self.descriptor_size(path, id) {
            // A non-empty `String`'s BYTES live elsewhere in the region, so the
            // descriptor bounds only the `(position, len)` handle — but the
            // declaration DOES spell the content's extent, and this is where it
            // is read. `Types.ck`: `newtype String<size: Size> = (| position,
            // len |) composes Sized<String, size>`, and `Sized`'s contract is
            // "size_of = size, by construction". `size` is therefore the
            // content's maximum in bytes, exactly as `N` is `List<T, N>`'s
            // element count — the same written-bound shape, read by the same
            // [`written_bound`].
            //
            // Bare `String` carries the bound too: `type String = String<64>`
            // is a LOCKED same-name alias (docs/values.md, owner 2026-07-11),
            // so the resolver hands this walk `Int(64)` for an unadorned
            // `String`. There is no "unparameterized String" case to special-
            // case — only a String whose bound is not a written constant.
            //
            // `EmptyString` spells the same two words and has no content, so it
            // needs no such row and is not recognised here at all.
            if self.layout.is_string(id) {
                match written_bound(args) {
                    Some(n) => {
                        descriptor.bounded_bytes = descriptor.bounded_bytes.saturating_add(n);
                    }
                    // The bound is not a written constant — a `size` parameter
                    // still generic at this walk. Honest over a number: no
                    // arithmetic is invented for it.
                    None => descriptor.unbounded.push(component(
                        path,
                        "String",
                        UnboundedReason::StringContent,
                    )),
                }
            }
            return descriptor;
        }
        // Not a list, not a variant, not a declared record, no declared
        // representation: an opaque nominal. Honest over a number — reported
        // unbounded, never a fabricated 0.
        let label = self.layout.type_name(id);
        unsizable(path, &label, UnboundedReason::Opaque)
    }

    /// The payload bytes of a variant (no tag): Σ of the positional payload
    /// slots. A payload-free variant (arity 0) is zero; a named-payload variant
    /// (arity > 0 with no positional types collected) is reported unbounded.
    fn walk_variant_payload(
        &mut self,
        path: &str,
        id: TypeId,
        args: &[Ty],
        arity: usize,
    ) -> TypeSize {
        if arity == 0 {
            return TypeSize::default();
        }
        let payloads = self.layout.variant_payload(id, args);
        if payloads.len() != arity {
            // Named-payload variants are not yet representable (their field types
            // are not collected). Honest report, not a guess.
            let label = self.layout.type_name(id);
            return unsizable(path, &label, UnboundedReason::NamedPayloadVariant);
        }
        if self.stack.contains(&id) {
            let label = self.layout.type_name(id);
            return unsizable(path, &label, UnboundedReason::Recursive);
        }
        self.stack.push(id);
        let name = self.layout.type_name(id);
        let mut out = TypeSize::default();
        for (i, p) in payloads.iter().enumerate() {
            let child = join_path(path, &format!("{name}.{i}"));
            out.combine(self.walk(&child, p));
        }
        self.stack.pop();
        out
    }

    /// A **declared** record (guarded by [`TypeLayout::is_record`] in
    /// [`Self::walk_nominal`]): Σ of its fields' sizes. A self-referential
    /// record (already on the expansion stack) is reported unbounded rather than
    /// looping. A declared record with no fields is genuinely zero bytes
    /// (header-less static frame layout) — distinct from an opaque nominal,
    /// which never reaches here.
    fn walk_record(&mut self, path: &str, id: TypeId) -> TypeSize {
        if self.stack.contains(&id) {
            let label = self.layout.type_name(id);
            return unsizable(path, &label, UnboundedReason::Recursive);
        }
        self.stack.push(id);
        let mut out = TypeSize::default();
        for (name, ty) in self.layout.record_fields(id) {
            let child = join_path(path, &name);
            out.combine(self.walk(&child, &ty));
        }
        self.stack.pop();
        out
    }

    /// The size of a `newtype`'s **declared representation** — Σ of the
    /// components [`TypeLayout::newtype_rep`] reports, walked by the same rules
    /// as any other component. `None` when `id` declares no representation.
    ///
    /// This is where `String`'s and `List`'s descriptor widths come from, and
    /// the reason neither has a constant: `Types.ck` declares both
    /// `= (| position: usize, len: usize |)`, so both read the same two `usize`
    /// leaves off the same table and cannot disagree with each other, with the
    /// declaration, or with the crossing layout codegen builds from it.
    fn descriptor_size(&mut self, path: &str, id: TypeId) -> Option<TypeSize> {
        let components = self.layout.newtype_rep(id);
        if components.is_empty() {
            return None;
        }
        // A representation naming its own type would not terminate; the same
        // expansion stack that guards records guards it.
        if self.stack.contains(&id) {
            let label = self.layout.type_name(id);
            return Some(unsizable(path, &label, UnboundedReason::Recursive));
        }
        self.stack.push(id);
        let mut out = TypeSize::default();
        for (name, ty) in components {
            let child = join_path(path, &name);
            out.combine(self.walk(&child, &ty));
        }
        self.stack.pop();
        Some(out)
    }

    /// A bounded `List<T, N>`: its **descriptor** + `N × stride(T)`. `stride(T)`
    /// is the element's full footprint. The descriptor is the
    /// `(position, len)` pair `Types.ck` declares — the byte-identical twin of
    /// `String`'s, read off the declaration ([`Self::descriptor_size`]), never a
    /// buffer-pointer word: a list value carries its `len`, which is what makes
    /// it a value rather than an address. A `List<T>` with no `N` value argument
    /// (or with no element) is reported unbounded (its descriptor stays
    /// counted).
    fn walk_list(&mut self, path: &str, id: TypeId, args: &[Ty]) -> TypeSize {
        let elem = args.iter().find(|a| !matches!(a, Ty::Value { .. }));
        let bound = written_bound(args);
        let label = self.layout.type_name(id);
        let Some(elem) = elem else {
            return unsizable(path, &label, UnboundedReason::ListWithoutBound);
        };
        let Some(descriptor) = self.descriptor_size(path, id) else {
            // No declared representation reached. Honest over a number.
            return unsizable(path, &label, UnboundedReason::Opaque);
        };
        let Some(n) = bound else {
            let mut out = descriptor;
            out.unbounded
                .push(component(path, &label, UnboundedReason::ListWithoutBound));
            return out;
        };
        let stride = self.walk(&join_path(path, "[]"), elem);
        let mut out = descriptor;
        out.bounded_bytes = out
            .bounded_bytes
            .saturating_add(n.saturating_mul(stride.bounded_bytes));
        // The element type's unbounded parts propagate (e.g. `List<String, N>`
        // has N bounded handles but unbounded character content).
        out.unbounded.extend(stride.unbounded);
        out
    }
}

/// The **written bound** of a parameterized value type — the one shape a
/// declared maximum takes in a type argument list: a `Ty::Value` holding an
/// `Int`. `List<T, N>` and `String<N>` both spell their maximum this way
/// (`Types.ck`), so both read it here rather than each knowing the shape.
///
/// `None` means the bound is not a written constant at this walk (a `size`
/// parameter still generic), which is a reason to report unbounded — never a
/// reason to substitute a default.
fn written_bound(args: &[Ty]) -> Option<u64> {
    args.iter().find_map(|a| match a {
        Ty::Value {
            value: ConstValue::Int(n),
            ..
        } => Some(*n),
        _ => None,
    })
}

/// A zero-bounded result carrying a single unbounded component.
fn unsizable(path: &str, label: &str, reason: UnboundedReason) -> TypeSize {
    TypeSize {
        bounded_bytes: 0,
        unbounded: vec![component(path, label, reason)],
    }
}

/// Build one [`UnboundedComponent`].
fn component(path: &str, ty: &str, reason: UnboundedReason) -> UnboundedComponent {
    UnboundedComponent {
        path: path.to_owned(),
        ty: ty.to_owned(),
        reason,
    }
}
