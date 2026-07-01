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
    let stdlib = root.join("tests").join("corpus").join("stdlib_old");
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
