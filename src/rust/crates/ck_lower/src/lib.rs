#![forbid(unsafe_code)]

//! The lowering crate: `HIR → Floor IR`, the first stage of the compile
//! pipeline past name resolution and type checking.
//!
//! "Lowering belongs to lowering, running belongs to running." This crate owns
//! the [`Floor IR`](floor_ir) — since LC2 a **block-based body with a primitive
//! scalar tier** (`Const` / `ScalarOp` / direct `Call` / a `Branch`-`Jump` CFG),
//! no longer a near-identity rename of the HIR — and the [`lower_body`] pass
//! that desugars into it: literal folding, scalar-operator selection, block
//! flattening, the scalar-`match` decision tree, and — since LC3 — the record
//! tier (construction / projection / destructure / `with`-update through the
//! memory primitives, over the [`layout`] frame law) all happen **here**, in
//! the pass, so the `ck_codegen` backend (the LC0 crate split) is a mechanical
//! Floor-core → Cranelift translation. Since LC4/LC5 the list / String-`+` /
//! payload-variant tiers desugar here too (a payload variant is a **tagged
//! record** over the same primitives — no new node). A construct the pass
//! cannot desugar is an honest [`LowerError`], never a guessed lowering. The
//! one transitional survivor is the mock-region residue (retires with mock
//! typing).
//!
//! See `docs/impl/lowering/` for the pipeline and the Floor IR design, and
//! repo-root `docs/lowering.md` for the LC cascade.

pub mod arena;
pub mod arena_cell;
pub mod floor_ir;
pub mod layout;
pub mod program_plex;
pub mod raise_cell;

mod lower;
pub use lower::{
    ArenaFacts, BoundsFacts, ConstFacts, ErrTypeFacts, ErrValueShape, GenericStamps, IntLeaf,
    IntegerRaises, LowerError, MethodImpls, PayloadSlot, PlexField, RaiseFacts, SeatFacts,
    TrailFacts, VariantFacts, VariantLayout, lower_body, lower_body_full, lower_body_with,
    read_bool_literal, read_int_literal,
};
