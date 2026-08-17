//! **The E0760 door** — `plan_determinism.md` §3 Stage U1, DET-2's retirement.
//!
//! An entry point whose composed footprint carries a component the compiler
//! cannot bound is a **check error**. `ckc sizes` still prints the analysis (a
//! diagnostic needs a body to point at), but a program whose memory use is not
//! provable no longer passes `ckc check` in silence — CLAUDE.md §1 rule 1, and
//! rule 2's named failure mode: "reporting the number in a query and letting the
//! binary link anyway is the failure mode, not the safeguard."
//!
//! # What the door prices, and what it does not
//!
//! **Entries, not declarations** (ruling #35 (b)): the door gates the memory a
//! program can use, not every declaration a project holds. An unbounded generic
//! `fn` nothing instantiates is not memory the program can reach, so it stays in
//! the [ledger](#the-two-sets) and never fires the door. The composed chain is
//! `deepest_chain_rec` over the closure-wide call graph.
//!
//! **Run entries AND test entries** (ruling #41, in law): `ckc test` compiles a
//! freestanding binary, so a test binary is a program and one law means no test
//! carve-out. A scope exemption would make the test path a shadow language where
//! the memory law does not apply.
//!
//! **Actor entries are NOT priced yet, and this is recorded, not hidden.** The
//! arena-root marker (`spawn` / `receive` as footprint roots) is flow-of-
//! execution modeling that `plan_call_stack` owns — ruling #40 folded it there
//! with a2. Measured at that ruling: zero actor entry chains carry unbounded in
//! the corpus, so the door's firing set is unaffected today. The gap stays loud
//! two ways rather than latent: the report prints the actor call-stack region as
//! **NOT COMPOSED**, never `0 B` (#40's binding condition — a number nobody
//! computed is a false proof in miniature), and DET-2's retirement note in
//! `plan_determinism.md` records it, so "the door landed" can never be read as
//! "actor stacks are proven".
//!
//! # The two sets
//!
//! The **ledger** (`tests/sizes_pin/unbounded_inventory.txt`) counts every row
//! the *analysis* cannot prove — 263 of them. The **door** refuses only what an
//! entry actually reaches. Door on the composition, ledger on the rows, and
//! neither one blind (#35). They converge as the analysis stops being blind:
//! the a1 cross-module fix moved the door from 3 apps to 5 by retracting two
//! false proofs.
//!
//! # The carrier ledger — #13's staging, per app
//!
//! The door lands on a corpus that already carries unbounded footprints, and
//! `tests/corpus*` is positive-only. Ruling #41 chose the drive-to-0 staging
//! applied per app rather than parking apps or holding the door: a listed
//! carrier is **downgraded** (its entry does not fail `ckc check`) until the gap
//! that causes it closes. Three clauses, all binding:
//!
//! 1. **Every entry bears a one-line justification naming the gap that retires
//!    it** — [`CARRIERS`] below. A carrier nobody can justify is not a carrier;
//!    it is an unproven program, and the door refuses it.
//! 2. **Shrink-only, with the count asserted** in the architecture suite
//!    (`architecture/door.rs`, error-level). Fixing a gap lowers the number in
//!    the same commit.
//! 3. **Admission is CLOSED.** A new app that arrives carrying an unbounded
//!    footprint is refused outright — no new entries, ever. A ratchet that
//!    admits new entries is a ceiling, and a ceiling is debt.

use std::path::Path;

use ck_load::LoadedProject;

use crate::load::CheckedClosure;

/// One downgraded app, and the gap whose closure retires it.
pub struct Carrier {
    /// The app directory's own name (`tests/corpus/<app>` /
    /// `tests/corpus_test_run/<app>`) — the key, because an app moves between
    /// corpus roots without changing identity.
    pub app: &'static str,
    /// The one line clause 1 requires: what the compiler cannot do yet, named
    /// specifically enough that closing it is a findable piece of work.
    pub why: &'static str,
}

/// The closed, shrink-only carrier list. **Admission is closed** — see clause 3.
///
/// Grouped by the gap that retires them, because the gaps retire whole groups.
pub const CARRIERS: &[Carrier] = &[
    // -- the lowering gaps: bodies the Floor IR pass cannot lower, so their
    //    allocations are unmeasurable (`UnboundedReason::UnlowerableBody`).
    //    Retired by the `ck_lower` work that closes each named LowerError.
    // `ml_othello` removed 2026-08-17, and NOT because its gap closed: the app
    // itself was deleted from the corpus (owner). Its clause-1 line named
    // `LowerError::{WithMutTarget, MixedArmValues, MutLocalShape}`. `with mut`
    // over a whole record local since lowers, but **`MixedArmValues` and
    // `MutLocalShape` are still open compiler gaps** — they simply have no
    // corpus carrier now. Recorded here rather than dropped silently: a carrier
    // list is evidence of what the compiler cannot do, and deleting the app
    // that demonstrated a gap does not close the gap. If a future app trips
    // either one, it is a NEW carrier and clause 3's closed admission applies.
    // `lists` retired 2026-08-17: `LowerError::ListLayout — indexing a list
    // literal of records does not lower`. Closed — a record element's read is
    // now its strided address (`ck_lower::lower::list_slot`), the app's bodies
    // all lower, and it dropped out of `tests/sizes_pin/unbounded_inventory.txt`
    // entirely (12 apps → 11). Clause 3 is shrink-only: a carrier whose gap
    // closed is REMOVED, not left listed.
    // -- the generic-instantiation gap: a generic fn's DECLARATION is priced
    //    with its type parameter un-instantiated, so the entry that calls it
    //    inherits `?`. Retired when the size walk prices per instantiation
    //    (the stamps already exist — `generic_cross_module` proves the
    //    monomorphization registry threads cross-module).
    Carrier {
        app: "generic_id",
        why: "un-instantiated generic parameter — the size walk prices a generic \
              fn's declaration, never its instantiations; retires when it prices \
              per stamp",
    },
    Carrier {
        app: "generic_thread",
        why: "un-instantiated generic parameter — same gap as `generic_id`, through \
              a two-hop chain",
    },
    Carrier {
        app: "generic_cross_module",
        why: "un-instantiated generic parameter — same gap as `generic_id`, across \
              a module boundary",
    },
    Carrier {
        app: "turbofish_two_surface",
        why: "un-instantiated generic parameter — same gap as `generic_id`, reached \
              through both turbofish surfaces",
    },
    // -- the test-substrate gap: a `test fn` that takes a mock effect parameter
    //    binds it at a type the checker leaves `Unknown`, so the test entry's
    //    frame carries an unresolved slot. Retired by the EFFECT-MOCK WIRING
    //    slice that gives a mock parameter its resolved type (re-attributed per
    //    questions.md #45 — 3d as scoped passes `mocks: &[]` and cannot retire
    //    these; 3d/LC8 was the wrong owner).
    Carrier {
        app: "greeter",
        why: "unresolved type at a `test fn`'s mock effect parameter (`l: Log`); \
              retires with the effect-mock wiring slice (#45)",
    },
    Carrier {
        app: "greeter_two_tests",
        why: "unresolved type at a `test fn`'s mock effect parameter, twice; \
              retires with the effect-mock wiring slice (#45)",
    },
    Carrier {
        app: "mock_dispatch",
        why: "unresolved type at a `test fn`'s bundled-mock parameter; retires \
              with the effect-mock wiring slice (#45)",
    },
    Carrier {
        app: "mock_mutate",
        why: "unresolved type at a `test fn`'s bundled-mock parameter; retires \
              with the effect-mock wiring slice (#45)",
    },
    Carrier {
        app: "mock_state",
        why: "unresolved type at a `test fn`'s bundled-mock parameter; retires \
              with the effect-mock wiring slice (#45)",
    },
    Carrier {
        app: "mock_two_tests",
        why: "unresolved type at a `test fn`'s bundled-mock parameter, twice; \
              retires with the effect-mock wiring slice (#45)",
    },
];

/// Whether `app_root` is a listed carrier — keyed on the app directory's own
/// name, so an app moving between corpus roots keeps its entry.
#[must_use]
pub fn is_carrier(app_root: &Path) -> bool {
    let Some(name) = app_root.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    CARRIERS.iter().any(|c| c.app == name)
}

/// Append the E0760 refusals (`crate::door`) for a closure that is otherwise
/// clean.
///
/// **Only when clean**, for one reason and one consequence. The reason: a
/// footprint is a question about a program that type-checks — asking it of a
/// program that does not is asking what a broken thing would have used. The
/// consequence, welcome but secondary: the pass is a second full analysis, and
/// this keeps it off every already-failing cell and file.
///
/// A listed carrier is skipped whole (`door::is_carrier`) — ruling #41's
/// staging, per app, with the justification and the shrink-only count living in
/// `crate::door`.
pub(crate) fn add_footprint_refusals(
    checked: &mut CheckedClosure,
    loaded: &LoadedProject,
    app_root: &Path,
    stdlib_root: &Path,
) {
    if !checked.stdlib.is_empty()
        || checked
            .diagnostics
            .iter()
            .any(|f| !f.diagnostics.is_empty())
        || is_carrier(app_root)
    {
        return;
    }
    let Ok(faults) = crate::compile::app_footprint_faults(app_root, stdlib_root) else {
        // The footprint pass refused the closure the check pass just accepted.
        // Not this door's fact to report: whatever it saw belongs to whichever
        // stage owns it, and inventing a memory diagnostic out of it would
        // attribute the wrong cause.
        return;
    };
    for fault in faults {
        // The analysis's own words, deduplicated, in report order — never a
        // category this diagnostic invented.
        let mut reasons: Vec<String> = Vec::new();
        for c in &fault.components {
            let r = crate::progress::reason_label(c.reason).to_owned();
            if !reasons.contains(&r) {
                reasons.push(r);
            }
        }
        let diag = ck_types::e0760(&fault.label, fault.kind.program(), &reasons, fault.span);
        if let Some(file) = checked
            .diagnostics
            .iter_mut()
            .find(|f| crate::load::display_path(&f.path) == fault.file)
        {
            file.diagnostics.push(diag);
            continue;
        }
        // A file with no prior diagnostics is OMITTED from the list (a clean
        // file carries no entry), and an unprovable footprint is usually the
        // first thing wrong with an otherwise clean page — so the bucket has to
        // be created, not found, or the refusal would be computed and dropped.
        let Some(f) = loaded
            .module_files()
            .find(|f| crate::load::display_path(&f.path) == fault.file)
        else {
            continue;
        };
        checked.diagnostics.push(crate::load::FileDiagnostics {
            path: f.path.clone(),
            src: f.src.clone(),
            written_src: f.written_src.clone(),
            diagnostics: vec![diag],
        });
    }
    // The list is walked in path order everywhere downstream (`ckc check`'s
    // output, the trap reconcile); a created bucket must not land at the end.
    checked.diagnostics.sort_by(|a, b| a.path.cmp(&b.path));
}
