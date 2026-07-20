//! Gate for the `ckc disassemble` verb (owner-directed tooling slice,
//! 2026-07-20): godbolt-style assembly visibility as a first-class compiler
//! verb. Drives the REAL `ckc` binary — the true CLI surface — over an existing
//! corpus stone (`greeter`), asserting the three behaviours the verb promises:
//!
//!   (a) a bare `disassemble <app>` prints the full disassembly, which carries a
//!       known emitted function symbol (`ck_entry`) and more than one function
//!       block (it is the whole `.text`, not a fragment);
//!   (b) `disassemble <app> <query>` filters to just the matching function(s) —
//!       one `ck_entry` block — headed by its own function banner and the
//!       "matching" note;
//!   (c) a garbage query matches nothing, lists the available function symbols
//!       (incl. `ck_entry`) to stderr, and exits **non-zero** (code 1).
//!
//! Placed in the `ckc` crate's `tests/` (not `ck_driver`'s) on purpose: the verb
//! is a CLI surface, so the gate exercises the built `ckc` binary via
//! `CARGO_BIN_EXE_ckc` — which also GUARANTEES cargo links `ckc` (and, through
//! its `ck_driver` build dep, the freestanding crt `ck_start.o` beside it)
//! before the test runs, so `cargo test -p ckc` is self-contained. Host binutils
//! (`objdump`) is a hard requirement, matching the sibling freestanding gates
//! (`ck_driver/tests/freestanding_actor_run.rs` et al.), none `#[ignore]`d.

use std::path::PathBuf;
use std::process::Command;

/// The stable emitted entry symbol every freestanding ELF carries — the
/// `FnId`-independent anchor the assertions key on (a `ck_user_fn_<id>` number
/// would drift with internal numbering; `ck_entry` never does).
const KNOWN_SYMBOL: &str = "ck_entry";

/// A bare `ckc disassemble <app>` prints the full disassembly: it succeeds,
/// names the known `ck_entry` symbol, and shows more than one function block.
#[test]
fn full_disassembly_contains_a_known_symbol_and_many_blocks() {
    let out = run_disassemble(&["disassemble", &greeter(), "--stdlib", &stdlib()]);
    assert!(
        out.status.success(),
        "`ckc disassemble <greeter>` should exit 0; stderr:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains(KNOWN_SYMBOL),
        "full disassembly should name the `{KNOWN_SYMBOL}` symbol; got:\n{stdout}"
    );
    let blocks = stdout.matches(";; ── fn `").count();
    assert!(
        blocks > 1,
        "full disassembly should show many function blocks, saw {blocks}"
    );
}

/// `ckc disassemble <app> ck_entry` filters to just the matching function: the
/// `ck_entry` block, headed by its banner and the "matching" note, and nothing
/// but that one block.
#[test]
fn a_query_filters_to_just_the_matching_function() {
    let out = run_disassemble(&[
        "disassemble",
        &greeter(),
        KNOWN_SYMBOL,
        "--stdlib",
        &stdlib(),
    ]);
    assert!(
        out.status.success(),
        "a matching query should exit 0; stderr:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains(&format!(";; ── fn `{KNOWN_SYMBOL}`")),
        "the filtered output should carry the `{KNOWN_SYMBOL}` header; got:\n{stdout}"
    );
    assert!(
        stdout.contains(&format!("matching `{KNOWN_SYMBOL}`")),
        "the note should say it filtered by the query; got:\n{stdout}"
    );
    let blocks = stdout.matches(";; ── fn `").count();
    assert_eq!(
        blocks, 1,
        "an exact-symbol query should select exactly one block, saw {blocks}"
    );
}

/// A garbage query matches nothing: the verb lists the available function
/// symbols (incl. the known `ck_entry`) to stderr and exits non-zero (code 1).
#[test]
fn a_no_match_query_lists_symbols_and_exits_non_zero() {
    let out = run_disassemble(&[
        "disassemble",
        &greeter(),
        "zzz_no_such_symbol",
        "--stdlib",
        &stdlib(),
    ]);
    assert!(!out.status.success(), "a no-match query must exit non-zero");
    assert_eq!(
        out.status.code(),
        Some(1),
        "a no-match query exits with code 1"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("available function symbols"),
        "a no-match query should list the available symbols; stderr:\n{stderr}"
    );
    assert!(
        stderr.contains(KNOWN_SYMBOL),
        "the listed symbols should include `{KNOWN_SYMBOL}`; stderr:\n{stderr}"
    );
}

/// Invoke the built `ckc` binary with `args`, capturing its output.
fn run_disassemble(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ckc"))
        .args(args)
        .output()
        .expect("spawn the `ckc` binary")
}

/// The `greeter` corpus app directory (a small, registered stone).
fn greeter() -> String {
    corpus().join("greeter").to_string_lossy().into_owned()
}

/// The freestanding stdlib root the suite injects (`--stdlib`).
fn stdlib() -> String {
    corpus().join("stdlib").to_string_lossy().into_owned()
}

/// The corpus root `<repo>/tests/corpus`, reached from this crate's manifest
/// dir (`<repo>/src/rust/crates/ckc`, four parents up to the repo root).
fn corpus() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut ancestors = manifest.ancestors();
    for _ in 0..4 {
        let _ = ancestors.next();
    }
    ancestors
        .next()
        .expect("repo root reachable from CARGO_MANIFEST_DIR")
        .join("tests")
        .join("corpus")
}
