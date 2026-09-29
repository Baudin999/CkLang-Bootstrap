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
    // The product modulo 2^size: the same instruction, never guarded (V5, R23).
    "imul_mod",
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
    // A file's size without a buffer: `lseek(fd, 0, SEEK_END)`.
    "lseek",
    // §2a — the ONE sanctioned non-1:1 grain (the recurring tick). No second
    // grain is ever added.
    "tick",
];

/// The **condemned-compound allow-list** (`plan_intrinsics.md` §3), and it is
/// **EMPTY** (slice 3d, 2026-08-14).
///
/// Every bare `= intrinsic` body the 1:1 criterion condemned used to be keyed
/// here `(module, fn)` with its owning-slice justification; the owning slice
/// re-expressed the entry as CkLang and deleted the row in the same commit
/// (`plan_execution.md` §2). The routing slice took five rows
/// (`dispatch`/`adopt`/`evict`/`raise_word` + the Scheduler kernel-cycle). The
/// last four — `Test::arm`/`head`/`entries`/`disarm`, the two-`Region` ambient
/// test cell — went with THIS slice: the run's verdicts aggregate in an
/// ordinary actor's state (`AssertActor.ck`), reached by the ordinary provider
/// dispatch every declared instance is reached by, because a declared
/// instance's location is a compile-time fact (owner ruling #43). They were not
/// re-homed between crates; they were deleted and re-expressed as CkLang, which
/// is the only legal direction.
///
/// **Zero is now the gate, loudly.** [`f2_no_condemned_compound_survives`]
/// asserts the emptiness on its own, so a re-opened allow-list fails the suite
/// with a message about the ratchet rather than quietly widening it. Admission
/// is closed: a compound is CkLang over the leaves, never a registry entry.
/// Kept in lockstep with `ck_resolve::intrinsics::is_condemned_compound`, which
/// is now a constant `false`.
const CONDEMNED_COMPOUNDS: &[(&str, &str, &str)] = &[];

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

/// **THE RATCHET, AT ZERO.** The condemned-compound allow-list is empty, and
/// this test is what keeps it empty.
///
/// A ratchet that never ratchets is a ceiling. This one reached its floor with
/// slice 3d, so the assertion stops being "no more than N" and becomes "none":
/// every `= intrinsic` body outside `Floor.ck` is E0309, with no exemption to
/// add a row to. Re-opening the list is a deliberate act that fails here first,
/// which is the whole point — admission is CLOSED (owner ruling #41's shape:
/// a ledger you can still add to is not a ledger).
#[test]
fn f2_no_condemned_compound_survives() {
    assert!(
        CONDEMNED_COMPOUNDS.is_empty(),
        "the condemned-compound allow-list is EMPTY and stays empty (slice 3d, \
         2026-08-14): the last four entries — the test floor's ambient cell \
         forms — were deleted and re-expressed as CkLang, not re-homed. \
         {} entr(y/ies) reappeared: {:?}. A compound is CkLang over the leaves, \
         never a registry entry; if a new one is genuinely unavoidable it is an \
         owner decision, not an allow-list edit.",
        CONDEMNED_COMPOUNDS.len(),
        CONDEMNED_COMPOUNDS
            .iter()
            .map(|(m, f, _)| format!("{m}::{f}"))
            .collect::<Vec<_>>()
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

    // Half A: every `intrinsic.<opcode>` in this repo's floor is a sanctioned
    // leaf or the tick grain. The set is `tests/corpus/**/Floor.ck` — the
    // oracle this repo owns. It also covered the self-hosted stdlib's
    // `src/cklang/stdlib/Floor.ck` until the split (`07a49fef`) moved the
    // language out; that file is the SIBLING repo's floor and answers to the
    // sibling's gate (CLAUDE.md §6 — the language is not duplicated here). A
    // path this repo cannot see is not a rule it can enforce.
    let floor_files: Vec<PathBuf> = collect_corpus_ck_files()
        .into_iter()
        .filter(|p| p.file_stem().is_some_and(|s| s == "Floor"))
        .collect();
    assert!(
        !floor_files.is_empty(),
        "no `Floor.ck` under tests/corpus — half A would pass vacuously, which \
         is the one way this rule can rot silently"
    );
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
    // that should have tightened. (Vacuous while the list is empty — and the
    // emptiness itself is gated by `f2_no_condemned_compound_survives`.)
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
