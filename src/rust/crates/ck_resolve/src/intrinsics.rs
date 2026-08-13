//! The **condemned-compound allow-list** — the residue of the deleted
//! name-keyed floor registry (`plan_intrinsics.md` §3, slice 1).
//!
//! Floor membership is no longer a Rust table: a floor leaf is "a fn whose
//! body is `intrinsic.<opcode>` **and** whose file is `Floor.ck`" — a
//! syntactic fact `collect_unknown_intrinsics` checks mechanically (and the
//! architecture test `ck_driver/tests/architecture/main.rs` pins). What
//! remains here is only the ratcheting allow-list of **condemned compound
//! forms**: bare `= intrinsic` bodies the 1:1 criterion forbids (each is a
//! lowering-pass desugaring or a multi-op wrapper, not a verbatim emission).
//! Every entry names its owning slice; that slice re-expresses it as CkLang
//! and deletes the entry in the same commit (`plan_execution.md` §2 — the
//! ratchet). The same set is pinned, with the same justifications, in the
//! architecture test's `CONDEMNED_COMPOUNDS` list.

/// Whether `Module::op` names an allow-listed condemned compound (a bare
/// `= intrinsic` body that survives only until its owning slice lands). Keyed
/// by the pair so a same-named op in two modules is distinct. Closed match, no
/// runtime allocation.
#[must_use]
pub(crate) fn is_condemned_compound(module: &str, op: &str) -> bool {
    // The routing slice (plan_actor_state.md §4/§8) deleted the Supervisor
    // special forms (`dispatch`/`adopt`/`evict`/`raise_word`) and the
    // Scheduler kernel-cycle with the design that owned them — the registry /
    // send / drain path is now plain CkLang over the floor. The ratchet
    // tightened; only the test floor's cell forms remain. The body dispatch
    // they were once expected to retire with is now a genuine floor leaf
    // (`Floor::call_indirect`) and did not take them: it made the cell
    // load-bearing instead. The evidence and the real owning slice are
    // recorded beside `CONDEMNED_COMPOUNDS`.
    matches!(
        (module, op),
        // Test.ck — owning slice: actors (the test floor is not special).
        // Pass-desugared stores/loads of the two-word test cell.
        ("Test", "arm" | "head" | "entries" | "disarm")
    )
}
