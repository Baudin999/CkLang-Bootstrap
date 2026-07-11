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
    matches!(
        (module, op),
        // Memory.ck rump — owning slice: alloc. `os_acquire`/`os_release` pair
        // an mmap'd address with its size (>1 op); re-expressed as Alloc.ck
        // CkLang wrappers over the pure `Floor::mmap`/`Floor::munmap` leaves.
        ("Memory", "os_acquire" | "os_release")
            // Supervisor.ck — owning slice: actors. Pass-desugared special
            // forms (`dispatch` → `CallIndirect`, `adopt`/`evict` → arena-cell
            // stores, `raise_word` → a raise-cell load), not emissions.
            | ("Supervisor", "dispatch" | "adopt" | "evict" | "raise_word")
            // Scheduler.ck — owning slice: actors. The kernel-cycle special
            // form the lowering pass desugars to the one sanctioned unbounded
            // back-edge (`ck_lower::lower::scheduler_lower`).
            | ("Scheduler", "cycle")
            // Test.ck — owning slice: actors (the test floor is not special).
            // Pass-desugared stores/loads of the two-word test cell.
            | ("Test", "arm" | "head" | "entries" | "disarm")
            // Bytes.ck — owning slice: prelude/String. String ABI-word
            // selection (a String is the two-word `(ptr, len)` pair; `of_str`
            // IS word 0, `str_len` word 1) — word selection, not an emission.
            | ("Bytes", "of_str" | "str_len")
    )
}
