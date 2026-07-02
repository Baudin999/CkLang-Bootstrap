#![forbid(unsafe_code)]

//! The lowering crate: `HIR → Floor IR`, the first stage of the compile
//! pipeline past name resolution and type checking.
//!
//! "Lowering belongs to lowering, running belongs to running." This crate owns
//! the [`Floor IR`](floor_ir) — since LC2 a **block-based body with a primitive
//! scalar tier** (`Const` / `IntOp` / direct `Call` / a `Branch`-`Jump` CFG),
//! no longer a near-identity rename of the HIR — and the [`lower_body`] pass
//! that desugars into it: literal folding, scalar-operator selection, block
//! flattening, and the scalar-`match` decision tree all happen **here**, in
//! the pass, so the `ck_codegen` backend (the LC0 crate split) is a mechanical
//! Floor-core → Cranelift translation. A construct the pass cannot desugar is
//! an honest [`LowerError`], never a guessed lowering. The transitional
//! high-level nodes (records / lists / String `+`) retire in LC3–LC5.
//!
//! See `docs/impl/lowering/` for the pipeline and the Floor IR design, and
//! repo-root `lowering.md` for the LC cascade.

pub mod arena;
pub mod floor_ir;

mod lower;
pub use lower::{ListMethods, LowerError, MatchArmTags, lower_body, lower_body_with};
