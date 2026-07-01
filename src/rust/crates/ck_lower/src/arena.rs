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
//! - **Record construction** ([`ExprKind::Record`]) — laid out as a static-frame
//!   record (`ck_lower::codegen::record`): its size is the record type's
//!   [`type_size`] (Σ of field widths).
//! - **List literal** ([`ExprKind::List`]) — an arena buffer via `ck_rt_alloc`
//!   (`ck_lower::codegen::list`): its size is the list type's [`type_size`]
//!   (handle + `N × stride`).
//! - **`String` concatenation** (an [`ExprKind::BinaryOp`] `+` whose result is a
//!   `String`) — a fresh `(ptr, len)` block via `ck_rt_alloc`
//!   (`ck_lower::codegen::concat`): its size is `String`'s [`type_size`] (the
//!   16-byte handle + *unbounded* content).
//!
//! What does **not** count: a `String`/`Int` **literal** (a literal lives in
//! read-only data, not the arena — `emit_string` materializes a `.rodata`
//! pointer), a reference to a parameter or local (register-passed), a scalar
//! `Int` `+` (an `iadd`, no allocation), a field projection or index-read (a load
//! from an already-counted receiver), and a bare call (the callee's own frame is
//! counted separately, on the call chain). Register-passed scalars never hit the
//! arena, so they are not a frame allocation.
//!
//! # Honesty when the type is absent
//!
//! The size of an allocation is its value's [`Ty`], read from the body's type
//! side-table ([`Body::type_of`]). The **run path lowers with an empty
//! `TypeckResults`** (`ck_driver`'s actor-emit path), so on real programs that
//! side-table is empty and an allocation carries no type. Per the slice's honesty
//! rule such an allocation is **never** guessed a number: it is reported as an
//! [`UnboundedReason::UntypedAllocation`] — the conservative direction (an
//! unprovable allocation is surfaced as unbounded, not silently assumed to fit).
//! With a populated side-table (the typed pipeline, and every unit test here) the
//! exact byte size is computed.
//!
//! A `+` whose result type is a **known non-`String`** scalar (an `Int` add) is
//! *not* an allocation and contributes nothing. A `+` with **no** recorded type
//! is treated as a candidate allocation (untyped) — in an actor/user-fn body
//! feeding an effect op, the only `+` codegen lowers in that position is a
//! `String` concat, so surfacing an untyped `+` as unbounded is both honest and
//! safe (over-reporting, never under-reporting, the arena bound).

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
    let mut out = TypeSize::default();
    for (i, expr) in body.iter().enumerate() {
        let id = ExprId(u32::try_from(i).expect("ck_lower: ExprId space exhausted (> u32::MAX)"));
        if let Some(size) = alloc_size_of(body, id, expr, layout) {
            out.combine(size);
        }
    }
    out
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
) -> Option<TypeSize> {
    match &expr.kind {
        ExprKind::Record { .. } => Some(typed_alloc(body, id, layout, "record")),
        ExprKind::List { .. } => Some(typed_alloc(body, id, layout, "list")),
        ExprKind::BinaryOp { op: BinOp::Add, .. } => concat_alloc(body, id, layout),
        _ => None,
    }
}

/// Size a record / list allocation from its recorded value type: exact
/// [`type_size`] when the type is present, else an honest untyped-allocation
/// component (the run path's empty type side-table).
fn typed_alloc(body: &Body, id: ExprId, layout: &impl TypeLayout, kind: &str) -> TypeSize {
    match body.type_of(id) {
        Some(ty) => type_size(ty, layout),
        None => TypeSize::unbounded_component(kind, kind, UnboundedReason::UntypedAllocation),
    }
}

/// Size a `+` node as an allocation *iff* it concatenates `String`s. A
/// `String`-typed `+` allocates a `String` (16-byte handle + unbounded content);
/// a known non-`String` `+` (an `Int` add) allocates nothing (`None`); an untyped
/// `+` is a candidate allocation reported unbounded (honest — see module docs).
fn concat_alloc(body: &Body, id: ExprId, layout: &impl TypeLayout) -> Option<TypeSize> {
    match body.type_of(id) {
        Some(ty @ (Ty::String | Ty::EmptyString)) => Some(type_size(ty, layout)),
        Some(_) => None,
        None => Some(TypeSize::unbounded_component(
            "concat",
            "String",
            UnboundedReason::UntypedAllocation,
        )),
    }
}

#[cfg(test)]
mod tests;
