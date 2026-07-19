//! `ckc check <dir> --traps` lowers the project-closure front-end's diagnostics
//! to the `trap.md` grammar through the same `ck_cktest::diagnostics_to_traps`
//! converter the corpus reconcile gate reads — so the command that *fills*
//! `trap.md` and the gate that *checks* it cannot diverge.
//!
//! This asserts the *shape* of what [`ck_driver::project_traps`] emits (valid
//! `E####` codes, 1-based spans, `PascalCase` `.ck` headings), not a specific app's
//! diagnostic set — so it stays green as the compiler ratchets the corpus traps
//! down toward zero.

use std::path::PathBuf;

/// `<repo>/`, four parents up from this crate's `CARGO_MANIFEST_DIR`
/// (`<repo>/src/rust/crates/ck_driver`). Mirrors `tests/corpus.rs`.
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(4)
        .expect("repo root reachable from CARGO_MANIFEST_DIR")
        .to_path_buf()
}

#[test]
fn project_traps_emit_wellformed_grammar_for_todo() {
    let root = repo_root();
    let dir = root.join("tests").join("corpus").join("todo");
    let stdlib = root.join("tests").join("corpus").join("stdlib");
    assert!(
        dir.is_dir(),
        "corpus `todo` app exists at {}",
        dir.display()
    );

    for (file, traps) in ck_driver::project_traps(&dir, &stdlib) {
        // Every block heads a PascalCase `.ck` module file.
        assert!(
            std::path::Path::new(&file)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("ck")),
            "trap heading names a `.ck` file: {file}"
        );
        assert!(
            file.chars().next().is_some_and(|c| c.is_ascii_uppercase()),
            "trap heading names a module (PascalCase) file: {file}",
        );
        // Every lowered line is the `E####: line, col` grammar the gate parses.
        for trap in &traps {
            assert!(
                trap.code.starts_with('E') && trap.code[1..].bytes().all(|b| b.is_ascii_digit()),
                "well-formed diagnostic code in {file}: {}",
                trap.code,
            );
            assert!(
                trap.line >= 1 && trap.col >= 1,
                "1-based span in {file}: {trap}"
            );
        }
    }
}

/// F5a — `ckc check <dir>` runs the type checker, so a program that
/// name-resolves cleanly but is ill-typed is REPORTED (before this slice it was
/// silently "clean", disagreeing with `ckc run`). The `check_tyerr` fixture is a
/// `-> Int` main whose body is a `String` literal: resolution is clean, but the
/// return surface is a type error (E0722). The check path
/// (`app::closure_check_diagnostics`) surfaces it; the resolution-only reconcile
/// path (`app::closure_diagnostics`) must NOT — the two contracts stay distinct.
#[test]
fn ckc_check_reports_a_type_error_that_resolution_alone_misses() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("check_tyerr");
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
    assert!(
        dir.is_dir(),
        "check_tyerr fixture exists at {}",
        dir.display()
    );

    // The check path type-checks: the ill-typed `fn main` fires E0722.
    let checked = ck_driver::app::closure_check_diagnostics(&dir, &stdlib);
    let checked_codes: Vec<&str> = checked
        .iter()
        .flat_map(|(_, _, diags)| diags.iter().map(|d| d.code))
        .collect();
    assert!(
        checked_codes.contains(&"E0722"),
        "`ckc check` must surface the return-surface type error E0722; got {checked_codes:?}"
    );

    // The resolution-only reconcile path is unchanged: no type diagnostic, so
    // this fixture reads as front-end-clean there (its module resolves fine).
    let resolved = ck_driver::app::closure_diagnostics(&dir, &stdlib);
    let resolved_codes: Vec<&str> = resolved
        .iter()
        .flat_map(|(_, _, diags)| diags.iter().map(|d| d.code))
        .collect();
    assert!(
        !resolved_codes.contains(&"E0722"),
        "the resolution-only path must not run the type checker; got {resolved_codes:?}"
    );
}

/// C1 (OQ#25) — the const-eval fold produces an EXACT computed result type. The
/// `size_fold` fixture's `("a" ++ "b") == "cd"` folds the size-generic Concat
/// head `String<sa + sb>` to `String<4>` (routed `+`→`Add<u16,u16,u16>`→
/// `Floor::iadd`→leaf fold) and then trips the homogeneous-`Equals<String<n>>`
/// repeated-value-param conflict (n = 4 vs 2). E0749 fires ONLY if the fold
/// computed a concrete `String<4>`; a failed fold (`Unknown`) would short-circuit
/// the `==` receiver and raise nothing. So E0749's presence is a positive proof
/// the cross-page const-eval engine folded `2 + 2 = 4` through the real bodies.
#[test]
fn ckc_check_size_generic_fold_computes_exact_result_and_trips_e0749() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("size_fold");
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
    assert!(
        dir.is_dir(),
        "size_fold fixture exists at {}",
        dir.display()
    );

    let checked = ck_driver::app::closure_check_diagnostics(&dir, &stdlib);
    let codes: Vec<&str> = checked
        .iter()
        .flat_map(|(_, _, diags)| diags.iter().map(|d| d.code))
        .collect();
    assert!(
        codes.contains(&"E0749"),
        "the size-generic `++` must fold to an exact `String<4>` and trip the \
         homogeneous-`Equals` conflict E0749; got {codes:?}"
    );
}
