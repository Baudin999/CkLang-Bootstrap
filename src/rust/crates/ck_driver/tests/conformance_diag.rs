//! Golden diagnostic fixtures.
//!
//! Each pair `tests/diag/<name>.ck` + `tests/diag/<name>.expected` is loaded,
//! the source is lexed, the diagnostics are rendered via `ck_diag::render`,
//! and the result is compared byte-for-byte against the expected file. The
//! same fixtures will eventually be re-run against the self-hosted compiler
//! to enforce parity between implementations.

use std::fs;
use std::path::PathBuf;

use ck_diag::render;
use ck_lex::lex;
use ck_span::FileId;

#[test]
fn diag_fixtures_match_golden() {
    let dir = repo_root().join("tests").join("diag");
    let mut failures = Vec::new();
    let mut ran = 0usize;

    for entry in fs::read_dir(&dir).unwrap_or_else(|e| panic!("read {dir:?}: {e}")) {
        let entry = entry.expect("dir entry");
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("ck") {
            continue;
        }
        let expected_path = path.with_extension("expected");
        let source = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path:?}: {e}"));
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|e| panic!("read {expected_path:?}: {e}"));

        let out = lex(FileId(0), &source);
        let rendered: String = out.diagnostics.iter().map(render).collect();

        if rendered != expected {
            failures.push(format!(
                "fixture mismatch: {}\n--- expected ---\n{expected}--- actual ---\n{rendered}---",
                path.display()
            ));
        }
        ran += 1;
    }

    assert!(ran > 0, "no diag fixtures found under {dir:?}");
    assert!(
        failures.is_empty(),
        "{n} diag fixture(s) drifted:\n\n{joined}",
        n = failures.len(),
        joined = failures.join("\n\n")
    );
}

fn repo_root() -> PathBuf {
    // CARGO_MANIFEST_DIR is `<repo>/src/rust/crates/ck_driver`. Strip four
    // segments to reach the repo root.
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for _ in 0..4 {
        p = p.parent().expect("repo root").to_path_buf();
    }
    p
}
