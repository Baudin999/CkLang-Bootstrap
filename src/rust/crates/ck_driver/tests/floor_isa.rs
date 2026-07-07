//! The **floor-ISA enumerability pin** (MA1.5b — plan row 14a's closing
//! acceptance): after the `Meta.ck` special-form rewrite, the ONLY names the
//! compiler desugars below CkLang are the registered `= intrinsic` leaves of
//! the live stdlib — enumerable by `grep intrinsic` over
//! `tests/corpus/stdlib/` — and this test IS that grep, pinned:
//!
//! - the **`Memory` machine-op tier** (single Cranelift ops + the mmap pair),
//! - the **syscall leaves** (`Sys` — the per-OS table),
//! - the **cells** (`Test::arm/head/entries/disarm`, `Supervisor::adopt/
//!   evict` — the writable words),
//! - **`Supervisor::dispatch`** (the LC7 indirect call) and
//!   **`Supervisor::raise_word`** (the raise-cell read),
//! - the **String ABI-word selection pair** (`Bytes::of_str`/`str_len` — the
//!   `size_of` tier, pure word selection),
//! - **`Scheduler::cycle`** (`MA3c-2b`) — the KERNEL CYCLE, the one
//!   sanctioned unbounded back-edge (pass form; everything it repeats is
//!   the CkLang `Scheduler::step`).
//!
//! A NEW `= intrinsic` line in the stdlib fails this test until it is
//! deliberately added here — the closed-floor discipline as an error-level
//! gate, mirroring the compiler-side closed registry
//! (`ck_resolve::intrinsics`, whose E0309 membership check every stdlib
//! compile already enforces).

use std::collections::BTreeSet;
use std::path::PathBuf;

/// The pinned floor ISA: every `(module, fn)` the live stdlib declares
/// `= intrinsic`. Canonical prose: `docs/stdlib.md` §2's floor-ISA table.
const FLOOR_ISA: &[(&str, &str)] = &[
    // Memory.ck — the machine-op width tier + the OS memory pair.
    ("Memory", "os_acquire"),
    ("Memory", "os_release"),
    ("Memory", "size_of"),
    ("Memory", "handle_at"),
    ("Memory", "load"),
    ("Memory", "store"),
    // Sys.ck — the syscall leaves (the per-OS table).
    ("Sys", "write"),
    ("Sys", "openat"),
    ("Sys", "close"),
    ("Sys", "write_bytes"),
    // MA3b (2026-07-03) — the DELIBERATE 20 → 22 growth, the checkpoint's one
    // sanctioned ISA addition: the time pair. `clock_gettime`(228) reads into
    // a CkLang-built `timespec` scratch (Time.ck's `now` is the pure-CkLang
    // wrapper reading the two words back via `Memory::load`); `nanosleep`(35)
    // parks the kernel on a CkLang-built `timespec` (the scheduler's park —
    // nothing spins). Both pass-through marshalling: no new marshal shape,
    // no pass special form.
    ("Sys", "clock_gettime"),
    ("Sys", "nanosleep"),
    // Supervisor.ck — the actor cell + dispatch + the raise-cell read.
    // NOT CORRECT (classification): these are pass-form desugarings
    // (`CallIndirect` / arena-cell + raise-cell load-store), NOT irreducible
    // floor. Each is expressible in CkLang once the surface can spell it
    // (LC7/LC8), and they are single-actor INTERIM placeholders. Only the `Sys`
    // syscalls and `Scheduler::cycle` are true floor (the only things CkLang
    // genuinely cannot express). Pinned here as `= intrinsic` for now;
    // reclassification is tracked in docs/bootstrap.md §7 (floor-ISA
    // classification) and docs/stdlib.md §2's floor-ISA table.
    ("Supervisor", "dispatch"),
    ("Supervisor", "adopt"),
    ("Supervisor", "evict"),
    ("Supervisor", "raise_word"),
    // MA3c-2b (2026-07-05) — the DELIBERATE 22 → 23 growth, the kernel
    // slice's ONE sanctioned addition: the KERNEL CYCLE. `Scheduler::cycle`
    // is the unbounded back-edge CkLang deliberately cannot spell (bounded-
    // everything: every surface loop declares its bound; indefiniteness
    // lives ONLY in the scheduler's park). Pass-lowered at the call site
    // (`ck_lower::lower::scheduler_lower`, the Supervisor::dispatch
    // precedent) to a Floor-IR loop head with NO bound guard around ONE
    // `Call(Scheduler::step)` + the post-call raise check — everything the
    // cycle repeats (drain, dispatch, the per-dispatch arena reset, the
    // park, drain-exit) is the CkLang `step`. No codegen target exists.
    ("Scheduler", "cycle"),
    // Test.ck — the test cell.
    // NOT CORRECT (classification): pass-form cell load-store, not irreducible
    // floor — see the Supervisor note above and docs/bootstrap.md §7.
    ("Test", "arm"),
    ("Test", "head"),
    ("Test", "entries"),
    ("Test", "disarm"),
    // Bytes.ck — the String ABI-word selection pair (MA1.5).
    ("Bytes", "of_str"),
    ("Bytes", "str_len"),
];

/// The live stdlib's actual `= intrinsic` declarations, scraped from source
/// — `(module, fn name)` per declaration line.
fn stdlib_intrinsics() -> BTreeSet<(String, String)> {
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
    let mut found = BTreeSet::new();
    for entry in std::fs::read_dir(&stdlib).expect("read the live stdlib") {
        let path = entry.expect("dir entry").path();
        if path.extension().is_none_or(|e| e != "ck") {
            continue;
        }
        let src = std::fs::read_to_string(&path).expect("read stdlib unit");
        let module = module_name(&src, &path);
        for line in src.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("//") || !trimmed.ends_with("= intrinsic") {
                continue;
            }
            let Some(rest) = trimmed.strip_prefix("fn ") else {
                continue;
            };
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            found.insert((module.clone(), name));
        }
    }
    found
}

/// The `mod Name` header of one stdlib unit.
fn module_name(src: &str, path: &std::path::Path) -> String {
    src.lines()
        .find_map(|l| l.trim().strip_prefix("mod "))
        .unwrap_or_else(|| panic!("{} has no `mod` header", path.display()))
        .trim()
        .to_owned()
}

/// The repo root, four parents above this crate's manifest dir.
fn repo_root() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut ancestors = manifest.ancestors();
    for _ in 0..4 {
        let _ = ancestors.next();
    }
    ancestors
        .next()
        .expect("repo root reachable from CARGO_MANIFEST_DIR")
        .to_path_buf()
}

/// The live stdlib's `= intrinsic` set is EXACTLY the pinned floor ISA —
/// nothing hidden, nothing stale, additions deliberate.
#[test]
fn the_floor_isa_is_exactly_the_pinned_set() {
    let pinned: BTreeSet<(String, String)> = FLOOR_ISA
        .iter()
        .map(|(m, f)| ((*m).to_owned(), (*f).to_owned()))
        .collect();
    let actual = stdlib_intrinsics();

    let unexpected: Vec<_> = actual.difference(&pinned).collect();
    let missing: Vec<_> = pinned.difference(&actual).collect();
    assert!(
        unexpected.is_empty() && missing.is_empty(),
        "the live stdlib's `= intrinsic` set diverged from the pinned floor \
         ISA (docs/stdlib.md §2).\n  undeclared in the pin: {unexpected:?}\n  \
         pinned but absent from source: {missing:?}\n\
         A new floor leaf must be added DELIBERATELY: register it in \
         `ck_resolve::intrinsics`, give it a codegen/pass lowering, pin it \
         here, and row it in docs/stdlib.md §2's floor-ISA table.",
    );
}
