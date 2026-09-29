#![forbid(unsafe_code)]

//! The type checker. This crate lifts name-resolved HIR handles into a `Ty`
//! the checker can compare and instantiate, assigns a type to every
//! expression, and checks every assignment / argument / return.
//!
//! **This file is a thin orchestrator**: crate-level docs, module declarations,
//! and `pub use` re-exports only — no type definitions, no logic, no inline
//! tests. The type IR is decomposed one-concern-per-file:
//!
//! - the [`Ty`] representation + its constructors / union normalization — `ty`;
//! - the [`assignable`] relation (CkLang's whole "subtyping," four cases) —
//!   `assignable`;
//! - the scalar-leaf classification (every scalar is a **declared** `Floor.ck`
//!   leaf `Ty::Nominal`; its machine facts are its interner-registered
//!   [`ck_hir::LeafRepr`], never a name) — `scalar`;
//! - the supporting leaves [`ConstValue`] / [`ExistentialKind`] /
//!   [`TypeVarId`] — one file each.
//!
//! Design: `docs/impl/type-system/type-representation.md` (the keystone) and the
//! TY1 spec `docs/impl/type-system/TY1-type-ir-and-assignability.md`.
//!
//! TY1 emits **no diagnostic**: assignability is a pure judgment the checker
//! consults; the first fired `E07xx` (an argument-type mismatch) lands with TY2.

// ---- the type IR (one concern per file) ------------------------------------
mod assignable;
pub use assignable::assignable;
mod bound_free;
pub use bound_free::{BoundRead, bound_free_slots, param_accepts};
mod const_value;
pub use const_value::{ConstExpr, ConstValue, ParamBound};
mod bounded_eval;
mod bounded_eval_model;
pub use bounded_eval::BoundedEvaluator;
pub use bounded_eval_model::{CallScalar, EvalError, LeafRefusal, Value};
mod const_eval;
mod prepared_body;
pub use const_eval::ConstEvalBodies;
mod existential_kind;
pub use existential_kind::ExistentialKind;
mod scalar;
pub use scalar::{
    bool_ty, char_ty, default_float_ty, default_int_ty, is_word_int_ty, leaf_repr_of, word_ty,
};
mod type_attrs;
pub use type_attrs::{AttrFoldError, TypeAttr, bare_nominal_ty, fold_type_attr, read_type_attr};
mod ty;
pub use ty::Ty;
mod type_var_id;
pub use type_var_id::TypeVarId;

// ---- the checker passes ----------------------------------------------------
mod lift;
pub use lift::{
    GenericParam, GenericParamKind, GenericParamMap, GlyphMethods, binder_list, check_type_heads,
    lift_required_type_ref, lift_type_ref,
};

mod signature;
pub use signature::{FnSignature, ParsedModule, SignatureTable, lift_signatures};

mod check;
mod check_block;
mod check_lit;
mod check_util;
mod coerce;
mod coherence;
mod coherence_key;
mod construct;
mod diag;
mod stamp;
/// **E0760**, the PROOF family's first code. Re-exported because it is the one
/// diagnostic in this module raised from OUTSIDE `ck_types`: the composed
/// footprint it refuses is assembled by the driver's size query, while the code
/// itself stays here with every other code so the family has one registry.
pub use diag::e0760;
pub use stamp::{StampEval, StampSubst};
mod field_access;
mod field_defaults;
mod fields;
mod generic_call;
mod impl_conformance;
mod seat_types;
pub use impl_conformance::check_impl_conformance;
mod impl_inst;
pub use impl_inst::binders_in_use;
mod instantiate;
mod known_value;
mod lambda;
mod let_pattern;
mod loops;
mod match_check;
pub use match_check::read_variant_pattern_head;
mod match_list;
mod method_call;
mod narrow;
mod newtype_ctor;
mod op_call;
mod panic_raise;
mod param_args;
mod param_bound;
mod param_scope;
mod pinned_call;
pub use param_args::check_value_param_args;
pub use param_bound::{bound_value, map_param_bounds, names_a_param_bound};
mod payload;
mod predicate;
mod predicate_check;
mod render;
pub use render::{TyDisplay, display};
mod trait_methods;
mod turbofish;
pub use turbofish::{read_call_turbofish_head, read_call_turbofish_type};
mod value_turbofish;
mod variant_ctor;
pub use check::{GenericInst, TypeckResults, check_fn_body};
pub use coherence::{ProjectCoherenceTable, Satisfies, build_coherence_table};
pub use fields::{FieldTypeTable, build_field_types, check_field_rules};
pub use method_call::ResolvedMethod;
pub use panic_raise::is_raise_op;
pub use payload::{PayloadTypeTable, build_payload_types};
pub use predicate::{Predicate, PredicateBound, lift_where_predicates};
pub use seat_types::SeatTypes;
pub use trait_methods::{TraitMethodSig, TraitMethodTable, build_trait_methods};

mod driver;
pub use driver::{ModuleTypecheck, type_check_module};

mod arena_size;
pub use arena_size::{
    ArenaSize, CallGraph, CallNode, CallStack, FrameLayout, FrameSlot, InternerLayout, Mailbox,
    ProjectSizeTable, TypeLayout, TypeSize, UnboundedComponent, UnboundedReason, arena_size,
    arena_size_with_mailbox, assemble_arena, capture_size, deepest_chain, deepest_chain_depth,
    deepest_chain_rec, frame_layout, trail_depth, type_size,
};
pub use field_defaults::check_field_defaults;

mod recursion;
pub use recursion::{RecGraph, RecNode, RecursionReport, analyze_recursion};
