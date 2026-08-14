//! The **condemned-compound allow-list** — the residue of the deleted
//! name-keyed floor registry (`plan_intrinsics.md` §3, slice 1).
//!
//! Floor membership is no longer a Rust table: a floor leaf is "a fn whose
//! body is `intrinsic.<opcode>` **and** whose file is `Floor.ck`" — a
//! syntactic fact `collect_unknown_intrinsics` checks mechanically (and the
//! architecture test `ck_driver/tests/architecture/main.rs` pins). What
//! remained here was the ratcheting allow-list of **condemned compound
//! forms**: bare `= intrinsic` bodies the 1:1 criterion forbids (each a
//! lowering-pass desugaring or a multi-op wrapper, not a verbatim emission).
//!
//! **IT IS EMPTY (slice 3d, 2026-08-14).** The last four —
//! `Test::arm`/`head`/`entries`/`disarm`, the ambient test cell the
//! soft-assert sink reached the running test's regions through — are DELETED,
//! not re-homed: the run's verdicts aggregate in an ORDINARY actor's state
//! (`AssertActor.ck`), reached by the ordinary provider dispatch every
//! declared instance is reached by, because a declared instance's location is
//! a compile-time fact (owner ruling #43). Shrink is the only legal direction
//! and the ratchet has reached zero; the architecture test's
//! `CONDEMNED_COMPOUNDS` asserts that it stays there, and admission is closed.
//!
//! The fn survives the emptying rather than being deleted with the list, and
//! deliberately: it is the single question `intrinsics_scan` asks, and the
//! answer being a constant `false` is the fact the gate pins. A future
//! compound would have to reopen an allow-list that is provably empty, which
//! is exactly the visibility a ratchet exists for.

/// Whether `Module::op` names an allow-listed condemned compound (a bare
/// `= intrinsic` body that survives only until its owning slice lands).
///
/// **The list is empty**: every `= intrinsic` body outside `Floor.ck` is
/// E0309. See the module docs.
#[must_use]
pub(crate) fn is_condemned_compound(_module: &str, _op: &str) -> bool {
    false
}
