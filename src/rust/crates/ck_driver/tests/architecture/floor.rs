//! F1/F2 — the slice-1 floor architecture rules (`plan_intrinsics.md` §5),
//! error-level like every rule in this harness:
//!
//!   F1: `intrinsic.<opcode>` is confined to `Floor.ck` — no other corpus
//!       `.ck`/`.ckh` file may name a machine opcode.
//!   F2: the floor registry is closed and 1:1 — every `intrinsic.<opcode>`
//!       in `Floor.ck` is a sanctioned §2 leaf (or the §2a `tick` grain), and
//!       every bare `= intrinsic` compound in the corpus is in the ratcheting
//!       `CONDEMNED_COMPOUNDS` allow-list with its owning-slice justification.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::workspace_root;

/// The sanctioned floor opcodes — `plan_intrinsics.md` §2 (the closed 1:1 set)
/// plus the §2a `tick` grain. The canonical enumeration is `Floor.ck` itself;
/// this list pins it closed: a NEW `intrinsic.<opcode>` fails F2 until it is
/// deliberately added here, in `Floor.ck`, and in the emitter, in one change.
const SANCTIONED_OPCODES: &[&str] = &[
    // Integer arithmetic + negate.
    "iadd",
    "isub",
    "imul",
    "ineg",
    // Divide & remainder (signed/unsigned split).
    "sdiv",
    "udiv",
    "srem",
    "urem",
    // Integer comparison (`icmp` + condition code, one mnemonic per cc).
    "icmp_eq",
    "icmp_ne",
    "icmp_slt",
    "icmp_sle",
    "icmp_sgt",
    "icmp_sge",
    "icmp_ult",
    "icmp_ule",
    "icmp_ugt",
    "icmp_uge",
    // Bitwise & shifts.
    "band",
    "bor",
    "bxor",
    "bnot",
    "ishl",
    "sshr",
    "ushr",
    // Width coercion.
    "ireduce",
    "sextend",
    "uextend",
    // Signed-int → float conversion (the ruled int→float law, debt #33).
    "fcvt_from_sint",
    // Float arithmetic + comparison.
    "fadd",
    "fsub",
    "fmul",
    "fdiv",
    "fneg",
    "fcmp_eq",
    "fcmp_ne",
    "fcmp_lt",
    "fcmp_le",
    "fcmp_gt",
    "fcmp_ge",
    // Memory machine-ops.
    "load",
    "store",
    // Control machine-op — the indirect call, under the leaf's own declared
    // signature (`Floor::call_indirect(f: Address) -> Unit` → a `() -> ()`
    // callee). The test floor's body dispatch is its first caller.
    "call_indirect",
    // Syscall leaves (the per-OS NUMBER lives in ck_codegen::resolution).
    "mmap",
    "munmap",
    "write",
    "openat",
    "close",
    "clock_gettime",
    "nanosleep",
    // IO widening (owner decision, 2026-07-19): file read + the socket family.
    "read",
    "socket",
    "connect",
    "sendto",
    "recvfrom",
    "bind",
    "listen",
    "getsockname",
    "setsockopt",
    "accept4",
    // §2a — the ONE sanctioned non-1:1 grain (the recurring tick). No second
    // grain is ever added.
    "tick",
];

/// The ratcheting **condemned-compound allow-list** (`plan_intrinsics.md` §3):
/// every bare `= intrinsic` body the 1:1 criterion condemns, keyed
/// `(module, fn)`, each with its owning-slice justification. The owning slice
/// re-expresses the entry as CkLang and DELETES it here in the same commit
/// (`plan_execution.md` §2). An entry without a justification is forbidden;
/// a stale entry (no matching source) fails the hygiene check. Kept in
/// lockstep with `ck_resolve::intrinsics::is_condemned_compound`.
const CONDEMNED_COMPOUNDS: &[(&str, &str, &str)] = &[
    // The routing slice deleted the Supervisor special forms
    // (dispatch/adopt/evict/raise_word) and the Scheduler kernel-cycle with
    // the design that owned them (plan_actor_state.md §4/§8) — the ratchet
    // tightened by five rows; only the test floor's cell forms remain.
    //
    // The `intrinsic.call_indirect` dispatch slice (2026-08-13) was planned to
    // retire these four and did NOT, on evidence: landing the real body
    // dispatch made them load-bearing rather than removable. Before it,
    // `Assert::soft_check` never ran and the cell was dead; after it, the cell
    // is the ONLY channel from an `Assert::check` at arbitrary depth inside a
    // dispatched body back to the running test's two regions — `Assert.ck`
    // reads `head()` / `entries()` to set the failed flag and append the wire
    // entry that `Test::run_one` then ships. Retiring them is therefore not a
    // consequence of dispatch; it is giving `Assert` a non-ambient channel,
    // which is exactly the owning slice named below (CLAUDE.md §4 — per-actor
    // state replaces the ambient cell; an interim second ambient shape would
    // only have to be deleted again).
    (
        "Test",
        "arm",
        "owning slice: actors — pass-desugared test-cell store (the test floor is not special)",
    ),
    (
        "Test",
        "head",
        "owning slice: actors — pass-desugared test-cell word load",
    ),
    (
        "Test",
        "entries",
        "owning slice: actors — pass-desugared test-cell word load",
    ),
    (
        "Test",
        "disarm",
        "owning slice: actors — pass-desugared test-cell zero-store",
    ),
];

/// The repo root: two levels above the workspace root (`<repo>/src/rust`).
pub(crate) fn repo_root() -> PathBuf {
    workspace_root()
        .parent()
        .and_then(Path::parent)
        .expect("repo root above src/rust")
        .to_path_buf()
}

/// Every `.ck` / `.ckh` file under `tests/corpus/`, recursively — the corpus
/// walker F1/F2 grep over. Panics if the corpus root is missing (the tests
/// must never silently pass by walking nothing).
pub(crate) fn collect_corpus_ck_files() -> Vec<PathBuf> {
    let root = repo_root().join("tests").join("corpus");
    assert!(root.is_dir(), "corpus root missing: {}", root.display());
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).expect("read corpus dir").flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "ck" || e == "ckh") {
                out.push(path);
            }
        }
    }
    out.sort();
    assert!(!out.is_empty(), "corpus walker found no .ck files");
    out
}

/// The `mod Name` header of one `.ck` unit (`None` for a headerless file).
fn ck_module_name(src: &str) -> Option<&str> {
    src.lines()
        .find_map(|l| l.trim().strip_prefix("mod "))
        .map(|rest| rest.split_whitespace().next().unwrap_or(""))
}

/// Every `intrinsic.<opcode>` occurrence in `src` (comments included — the
/// confinement is mechanical, not semantic). Requires an opcode identifier
/// after the dot, so English prose ending a sentence in "intrinsic." does not
/// count — only naming a machine op does.
fn intrinsic_opcodes(src: &str) -> Vec<String> {
    let mut ops = Vec::new();
    for (pos, _) in src.match_indices("intrinsic.") {
        let rest = &src[pos + "intrinsic.".len()..];
        let op: String = rest
            .chars()
            .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_')
            .collect();
        if !op.is_empty() {
            ops.push(op);
        }
    }
    ops
}

#[test]
fn f1_intrinsic_opcodes_confined_to_floor_ck() {
    let mut violations = Vec::new();
    for path in collect_corpus_ck_files() {
        let is_floor = path.file_stem().is_some_and(|s| s == "Floor");
        if is_floor {
            continue;
        }
        let src = fs::read_to_string(&path).expect("read corpus file");
        for (i, line) in src.lines().enumerate() {
            if !intrinsic_opcodes(line).is_empty() {
                violations.push(format!("{}:{}: {}", path.display(), i + 1, line.trim()));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "architectural-rule F1 violated: `intrinsic.<opcode>` may appear ONLY \
         in Floor.ck (plan_intrinsics.md §5.1) — everything else reaches the \
         machine by calling `Floor::<fn>`:\n  - {}",
        violations.join("\n  - ")
    );
}

#[test]
fn f2_floor_registry_is_closed_and_one_to_one() {
    let sanctioned: BTreeSet<&str> = SANCTIONED_OPCODES.iter().copied().collect();
    let allowed: BTreeSet<(&str, &str)> = CONDEMNED_COMPOUNDS
        .iter()
        .map(|(m, f, _)| (*m, *f))
        .collect();
    let mut violations = Vec::new();
    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();

    // Half A: every `intrinsic.<opcode>` in the floor (the live corpus copy
    // AND the authored repo-root spec) is a sanctioned leaf or the tick grain.
    let mut floor_files: Vec<PathBuf> = collect_corpus_ck_files()
        .into_iter()
        .filter(|p| p.file_stem().is_some_and(|s| s == "Floor"))
        .collect();
    floor_files.push(repo_root().join("Floor.ck"));
    for path in floor_files {
        let src = fs::read_to_string(&path).expect("read floor file");
        for op in intrinsic_opcodes(&src) {
            if !sanctioned.contains(op.as_str()) {
                violations.push(format!(
                    "{}: `intrinsic.{op}` is not a sanctioned §2 leaf (nor the §2a grain)",
                    path.display()
                ));
            }
        }
    }

    // Half B: every bare `= intrinsic` compound in the corpus is allow-listed
    // with its owning-slice justification.
    for path in collect_corpus_ck_files() {
        let src = fs::read_to_string(&path).expect("read corpus file");
        let module = ck_module_name(&src).unwrap_or("").to_owned();
        for (i, line) in src.lines().enumerate() {
            let trimmed = line.trim();
            if !trimmed.starts_with("fn ") || !trimmed.ends_with("= intrinsic") {
                continue;
            }
            let name: String = trimmed["fn ".len()..]
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if allowed.contains(&(module.as_str(), name.as_str())) {
                seen.insert((module.clone(), name));
            } else {
                violations.push(format!(
                    "{}:{}: bare `= intrinsic` compound `{module}::{name}` is not in \
                     CONDEMNED_COMPOUNDS — a compound is CkLang over the leaves, \
                     never a new registry entry",
                    path.display(),
                    i + 1
                ));
            }
        }
    }

    // Allow-list hygiene: a stale entry protects nothing and hides a ratchet
    // that should have tightened.
    for (m, f, _) in CONDEMNED_COMPOUNDS {
        if !seen.contains(&((*m).to_owned(), (*f).to_owned())) {
            violations.push(format!(
                "CONDEMNED_COMPOUNDS has a stale entry `{m}::{f}` (no matching \
                 `= intrinsic` source) — its owning slice landed; delete the entry"
            ));
        }
    }

    assert!(
        violations.is_empty(),
        "architectural-rule F2 violated (the floor registry is closed & 1:1, \
         plan_intrinsics.md §5.2):\n  - {}",
        violations.join("\n  - ")
    );
}
