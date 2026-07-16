//! FS5.1 — **body-allocation analysis**: a function's *frame arena footprint*.
//!
//! FS5.0 (`ck_types::arena_size`) sizes a frame from a *supplied* list of local
//! [`Ty`]s. But which of a body's expressions actually place a value **into the
//! arena** is a Floor-IR fact, so the walk that finds them lives here (`ck_lower`
//! owns the Floor IR and depends on `ck_types` — the split-by-responsibility
//! direction; the driver threads the number the rest of the way).
//!
//! # What allocates (reconciled with codegen)
//!
//! The owner's rule: "each method, when it allocates a variable, we keep space
//! for it." An expression counts here **only if it places a value in the arena** —
//! reconciled one-for-one with the codegen that emits the allocation:
//!
//! - **Record construction** ([`ExprKind::FrameAlloc`], desugared LC3; the
//!   transitional [`ExprKind::Record`] mock-append argument counts the same):
//!   its size is the record type's [`type_size`] (Σ of field widths).
//! - **List literal** ([`ExprKind::Alloc`], desugared LC4; the transitional
//!   [`ExprKind::List`] mock-initializer root counts the same) — an arena
//!   buffer via the alloc leaf: its size is the list type's [`type_size`]
//!   (handle + `N × stride`).
//! - **`String` concatenation** — since LC4 the desugared [`ExprKind::Alloc`]
//!   carries the concat's checked `String` type; the transitional
//!   [`ExprKind::BinaryOp`] `+` (the unchecked mock sliver) still counts as
//!   the concat candidate. Either way the size is `String`'s [`type_size`]
//!   (the 16-byte handle + *unbounded* content).
//!
//! What does **not** count: a `String`/`Int` **literal** (a literal lives in
//! read-only data, not the arena — `emit_string` materializes a `.rodata`
//! pointer), a reference to a parameter or local (register-passed), a scalar
//! `Int` `+` (an `iadd`, no allocation), a field projection or index-read (a load
//! from an already-counted receiver), and a bare call (the callee's own frame is
//! counted separately, on the call chain). Register-passed scalars never hit the
//! arena, so they are not a frame allocation.
//!
//! # Honesty when the type is absent (or `Unknown`)
//!
//! The size of an allocation is its value's [`Ty`], read from the body's type
//! side-table ([`Body::type_of`]). The run / test / actor paths lower with the
//! **real** per-body `TypeckResults` (LC1); the one surface still lowered
//! untyped is a mock op / seed / state-initializer body (unchecked by the A1
//! pass — `ck_driver::compile::mock`). Per the slice's honesty rule an
//! allocation with no usable type is **never** guessed a number: both a
//! **missing** side-table entry and a recorded fail-soft [`Ty::Unknown`] are
//! reported as an [`UnboundedReason::UntypedAllocation`] — the conservative
//! direction (an unprovable allocation is surfaced as unbounded, not silently
//! assumed to fit). Treating recorded-`Unknown` as "known, not a `String`"
//! would silently under-count the arena. With a real recorded type the exact
//! byte size is computed.
//!
//! A `+` whose result type is a **known non-`String`** scalar (an `Int` add) is
//! *not* an allocation and contributes nothing. A `+` with no usable type is
//! treated as a candidate allocation (untyped) — in an actor/user-fn body
//! feeding an effect op, the only `+` codegen lowers in that position is a
//! `String` concat, so surfacing an untyped `+` as unbounded is both honest and
//! safe (over-reporting, never under-reporting, the arena bound).

use ck_hir::{FnId, ItemRef, Resolution};
use ck_types::{Ty, TypeLayout, TypeSize, UnboundedReason, type_size};

use crate::floor_ir::{BinOp, Body, Expr, ExprId, ExprKind};

/// The **frame arena footprint** of one function body: the Σ of every arena
/// allocation reachable in the body's own expressions (see the module docs for
/// what counts). Feeds `ck_types::arena_size`'s call-stack region as one frame's
/// `frame_bytes`; the deepest chain over these is the whole call stack.
///
/// This counts a *single* frame — the body's own allocations. A call to another
/// user fn is **not** expanded here: that callee's frame is a separate node on
/// the call chain (`ck_driver`'s deepest-chain traversal owns composing them), so
/// counting it here too would double-count.
///
/// # Panics
/// Panics if the body's expression arena exceeds `u32::MAX` nodes — the same
/// bound `BodyBuilder::alloc` enforces when the arena is built, so this is
/// unreachable for any body that was successfully constructed.
#[must_use]
pub fn frame_alloc_footprint(body: &Body, layout: &impl TypeLayout) -> TypeSize {
    frame_alloc_footprint_with(body, layout, None)
}

/// [`frame_alloc_footprint`] over a body lowered with the **armed** arena
/// facts (FS8 — the one production shape): a pass-desugared arena allocation
/// is a `Call(Arena::alloc)` carrying the allocated value's stamped type, so
/// the walk counts a typed call to `arena_alloc` exactly as it counts an
/// [`ExprKind::Alloc`] node — same type, same size law, same honesty on a
/// missing/`Unknown` type. `None` counts only the unarmed vocabulary (the
/// pre-armed unit-test bodies).
///
/// # Panics
/// Panics if the body's expression arena exceeds `u32::MAX` nodes — the same
/// bound `BodyBuilder::alloc` enforces when the arena is built, so this is
/// unreachable for any body that was successfully constructed.
#[must_use]
pub fn frame_alloc_footprint_with(
    body: &Body,
    layout: &impl TypeLayout,
    arena_alloc: Option<FnId>,
) -> TypeSize {
    let mut out = TypeSize::default();
    for (i, expr) in body.iter().enumerate() {
        let id = ExprId(u32::try_from(i).expect("ck_lower: ExprId space exhausted (> u32::MAX)"));
        if let Some(size) = alloc_size_of(body, id, expr, layout, arena_alloc) {
            out.combine(size);
        }
    }
    out
}

/// Whether `expr` is the armed-shape arena allocation: a call whose callee is
/// a direct `Ref` to the located CkLang `Arena::alloc`.
fn is_arena_alloc_call(body: &Body, expr: &Expr, arena_alloc: Option<FnId>) -> bool {
    let Some(alloc_fn) = arena_alloc else {
        return false;
    };
    let ExprKind::Call { callee, .. } = &expr.kind else {
        return false;
    };
    matches!(
        body.expr(*callee).kind,
        ExprKind::Ref(Resolution::Item(ItemRef::Fn(id))) if id == alloc_fn
    )
}

/// The arena size an expression node allocates, or `None` if it allocates
/// nothing. A record / list allocates its value type's size; a `String`-typed
/// `+` allocates a `String`; a typed non-`String` `+` allocates nothing; an
/// untyped allocation is reported unbounded (honest, never guessed).
fn alloc_size_of(
    body: &Body,
    id: ExprId,
    expr: &Expr,
    layout: &impl TypeLayout,
    arena_alloc: Option<FnId>,
) -> Option<TypeSize> {
    // The armed shape (FS8): `Call(Arena::alloc)` — stamped with the
    // allocated value's type, counted exactly as the `Alloc` node it
    // desugared from (an untyped one is honestly unbounded).
    if is_arena_alloc_call(body, expr, arena_alloc) {
        return Some(scaled(
            typed_alloc(body, id, layout, "alloc"),
            body.alloc_factor(id),
        ));
    }
    match &expr.kind {
        // A desugared record construction / `with`-update (LC3): the pass
        // stamped the record's checked type on the `FrameAlloc` node, so the
        // walk sizes it exactly as it sized the pre-LC3 `Record` node. The
        // transitional `Record` (a mock-append argument since LC4) still
        // counts the same way.
        ExprKind::FrameAlloc { .. } | ExprKind::Record { .. } => {
            Some(typed_alloc(body, id, layout, "record"))
        }
        // A desugared arena allocation (LC4 `Alloc` — a list buffer or a
        // concat block): the pass stamped the allocated value's checked type
        // (the list type / `String`), so the walk sizes it exactly as it
        // sized the pre-LC4 `List` / String-`+` node. An untyped `Alloc`
        // (a list in an unchecked mock body) is honestly unbounded, exactly
        // like the untyped `List` node it desugared from.
        ExprKind::Alloc { .. } | ExprKind::List { .. } => Some(scaled(
            typed_alloc(body, id, layout, "list"),
            body.alloc_factor(id),
        )),
        ExprKind::BinaryOp { op: BinOp::Add, .. } => concat_alloc(body, id, layout),
        _ => None,
    }
}

/// Price an arena-allocation site × its loop factor (MA1.2, plan.md §4's
/// loop-sizing rule): a site inside a `while<N>` body runs up to N times (the
/// condition N + 1), nested loops multiply, and the analysis never assumes
/// per-iteration slot reuse (that needs the post-MA4 escape analysis). The
/// bounded bytes scale (saturating); an unbounded component stays unbounded —
/// ×N of unbounded is still unbounded, honestly. `FrameAlloc` / `Record`
/// sites never carry a factor — frame slots reuse ×1 by construction.
fn scaled(mut size: TypeSize, factor: u64) -> TypeSize {
    size.bounded_bytes = size.bounded_bytes.saturating_mul(factor);
    size
}

/// Size a record / list allocation from its recorded value type: exact
/// [`type_size`] when a real type is present, else an honest untyped-allocation
/// component — for a missing entry (an untyped-lowered body) **and** for a
/// recorded fail-soft [`Ty::Unknown`] alike (see module docs).
fn typed_alloc(body: &Body, id: ExprId, layout: &impl TypeLayout, kind: &str) -> TypeSize {
    match body.type_of(id) {
        Some(Ty::Unknown) | None => {
            TypeSize::unbounded_component(kind, kind, UnboundedReason::UntypedAllocation)
        }
        Some(ty) => type_size(ty, layout),
    }
}

/// Size a `+` node as an allocation *iff* it concatenates `String`s. A
/// `String`-typed `+` allocates a `String` (16-byte handle + unbounded content);
/// a known non-`String` `+` (an `Int` add) allocates nothing (`None`); a `+`
/// with no usable type — no entry, or a recorded fail-soft [`Ty::Unknown`] — is
/// a candidate allocation reported unbounded (honest — see module docs).
fn concat_alloc(body: &Body, id: ExprId, layout: &impl TypeLayout) -> Option<TypeSize> {
    let (string_id, empty_id) = body.string_ids();
    match body.type_of(id) {
        // A `String`/`EmptyString`-typed `+`, recognized by the well-known id
        // (values V4, owned debt #3), never by name — its `type_size` is the
        // 16-byte handle + (for a non-empty `String`) unbounded content.
        Some(ty @ Ty::Nominal { id, .. }) if Some(*id) == string_id || Some(*id) == empty_id => {
            Some(type_size(ty, layout))
        }
        Some(Ty::Unknown) | None => Some(TypeSize::unbounded_component(
            "concat",
            "String",
            UnboundedReason::UntypedAllocation,
        )),
        Some(_) => None,
    }
}

#[cfg(test)]
mod tests;
