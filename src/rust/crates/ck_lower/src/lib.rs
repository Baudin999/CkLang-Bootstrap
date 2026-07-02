#![forbid(unsafe_code)]

//! The lowering crate: `HIR → Floor IR`, the first stage of the compile
//! pipeline past name resolution and type checking.
//!
//! "Lowering belongs to lowering, running belongs to running." This crate owns
//! the [`Floor IR`](floor_ir) — a typed, owned tree like the HIR, but the stage
//! where the desugarings the floor has no primitive for are made explicit — and
//! the [`lower_body`] pass that produces it. At **F1** (this slice) the Floor IR
//! is the scaffold only: the types exist and the pass walks a typed body
//! losslessly (a near-identity projection). Cranelift emit and running are F2,
//! out of scope here — that backend lives in the `ck_codegen` crate (LC0 crate
//! split), which consumes this crate's public Floor IR.
//!
//! See `docs/impl/lowering/` for the pipeline and the Floor IR design, and
//! `docs/impl/lowering/00-lowering.md` for what F1 landed.

pub mod arena;
pub mod floor_ir;

mod lower;
pub use lower::{ListMethods, lower_body, lower_body_with};
