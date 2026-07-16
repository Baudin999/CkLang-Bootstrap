//! The driver-settled **variant facts** the pass consumes (LC5) — the one
//! nominal-fact channel for `data` variants, replacing the LC2 `MatchArmTags`
//! span→tag map (which it absorbs: an arm's tag is now `arm span → variant
//! TypeId → tag`, the same driver-resolved facts keyed once).
//!
//! `ck_lower` must not depend on `ck_resolve` / the interner, so the DRIVER
//! builds this table (`ck_driver::compile::maps::build_variant_facts`) from
//! the interner's `data_info` + the TY7 `PayloadTypeTable` and threads it into
//! [`crate::lower_body_with`]; the pass only reads it. Three keyed fact sets:
//!
//! - **arm heads** (`Span → TypeId`): every variant match-arm pattern's head,
//!   resolved off the CST by the driver (the head `TypeId` is not in the HIR).
//! - **tags** (`TypeId → i64`): every registered variant's P2.3 discriminant —
//!   its 0-based declaration index.
//! - **mixed-union layouts** (`TypeId → Option<VariantLayout>`): present ONLY
//!   for variants of a **payload-carrying union**. The union repr rule is
//!   per-UNION, decided from the declaration (`arenas.md` max-of-cases + tag):
//!   a union where every variant is payload-free keeps the immediate one-word
//!   tag repr (P2.3 — no entry here); a union with ANY payload-carrying
//!   variant is a **tagged record** — word 0 the tag, then the payload slots,
//!   width = tag + max over variants — and *every* variant of it (including
//!   the payload-free ones, e.g. `Maybe::None`) carries an entry. A `None`
//!   layout marks a mixed union whose frame is not expressible yet (a generic
//!   parent — generic-union layout instantiation is unbuilt; LC6 stamped
//!   generic *fns* only — a named-payload variant, a payload outside the frame
//!   law); the pass errors honestly on any use, never guessing a layout.

use std::collections::HashMap;
use std::rc::Rc;

use ck_hir::TypeId;
use ck_span::Span;

use crate::layout::ValueRepr;

/// One positional payload slot of a mixed-union variant: its byte offset
/// within the union frame (past the tag word) and its word shape.
///
/// Not `Copy` since [`ValueRepr`] no longer is (FC-a); cloned where moved.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PayloadSlot {
    /// The slot's byte offset from the union frame's base.
    pub offset: u32,
    /// The slot's word shape (the [`crate::layout`] frame law).
    pub repr: ValueRepr,
}

/// One variant's slice of its mixed union's tagged-record layout: the union's
/// total frame size (shared by every variant — the repr is per-union) and this
/// variant's positional payload slots (empty for a payload-free variant of a
/// mixed union).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct VariantLayout {
    /// The union frame's byte size: the tag word + the max payload bytes over
    /// all variants (`arenas.md` max-of-cases).
    pub union_size: u32,
    /// This variant's payload slots, in positional order.
    pub slots: Vec<PayloadSlot>,
}

/// The driver-settled variant fact table (see the module docs). Threaded into
/// [`crate::lower_body_with`]; an empty table (the actor / test / mock paths)
/// makes every variant arm and payload construction an honest error, exactly
/// the pre-LC5 behavior on those paths.
#[derive(Debug, Default, Clone)]
pub struct VariantFacts {
    /// Each variant match-arm head pattern, keyed by its pattern span
    /// (globally unique in the closure), to the variant it names.
    by_arm: HashMap<Span, TypeId>,
    /// Each registered variant's P2.3 integer tag.
    tags: HashMap<TypeId, i64>,
    /// Each mixed-union variant's tagged-record layout; `None` = the union is
    /// mixed but its frame is not expressible yet (honest error on use).
    mixed: HashMap<TypeId, Option<Rc<VariantLayout>>>,
}

impl VariantFacts {
    /// An empty table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Record that the variant match-arm pattern at `span` names `variant`.
    pub fn insert_arm(&mut self, span: Span, variant: TypeId) {
        self.by_arm.insert(span, variant);
    }

    /// Record `variant`'s P2.3 integer tag.
    pub fn insert_tag(&mut self, variant: TypeId, tag: i64) {
        self.tags.insert(variant, tag);
    }

    /// Record that `variant` belongs to a **mixed** (payload-carrying) union,
    /// with its tagged-record layout — or `None` when the union's frame is not
    /// expressible yet (the pass then errors honestly on any use).
    pub fn insert_mixed(&mut self, variant: TypeId, layout: Option<VariantLayout>) {
        self.mixed.insert(variant, layout.map(Rc::new));
    }

    /// The variant the arm pattern at `span` names, if the driver resolved one.
    #[must_use]
    pub(super) fn arm_variant(&self, span: Span) -> Option<TypeId> {
        self.by_arm.get(&span).copied()
    }

    /// The P2.3 tag of `variant`, if registered.
    #[must_use]
    pub(super) fn tag(&self, variant: TypeId) -> Option<i64> {
        self.tags.get(&variant).copied()
    }

    /// Whether `variant` belongs to a mixed union — i.e. its values take the
    /// tagged-record repr, never the immediate tag word.
    #[must_use]
    pub(super) fn is_mixed(&self, variant: TypeId) -> bool {
        self.mixed.contains_key(&variant)
    }

    /// The tagged-record layout of a mixed-union variant. `None` both for a
    /// non-mixed variant and for a mixed union marked inexpressible — callers
    /// gate on [`Self::is_mixed`] first and treat `None` as the honest error.
    #[must_use]
    pub(super) fn layout(&self, variant: TypeId) -> Option<Rc<VariantLayout>> {
        self.mixed.get(&variant)?.clone()
    }
}
