//! Parser-cleanliness check over `tests/corpus/stdlib/`.
//!
//! Each file under `tests/corpus/stdlib/` is one stdlib piece written in the
//! full intended CkLang. The contract this test asserts is **only** that the
//! parser accepts the file with zero diagnostics — later passes (resolution,
//! type-check, lowering, codegen) come online incrementally and are not
//! checked here. As stdlib files land they are added by name to
//! [`STDLIB_FILES`], and the test fails if any listed file fails to parse.
//!
//! Mirrors the path-resolution shape of [`ck_load/tests/corpus.rs`]:
//! `CARGO_MANIFEST_DIR` is `<repo>/src/rust/crates/ck_parser`, four levels
//! above the repo root, then `tests/corpus/stdlib/<name>.ck`.
//!
//! The stdlib has no compiler-internal owner; it is the language's own
//! surface, so its home in the test layout is the corpus folder rather than
//! a parser-fixture directory.

use std::path::PathBuf;

use ck_lex::lex;
use ck_parser::parse;
use ck_span::FileId;

/// Every stdlib file expected to parse cleanly today. Add new entries here
/// as their `.ck` file lands.
const STDLIB_FILES: &[&str] = &[
    "Error",
    "Panic",
    "Assert",
    "Log",
    "Alloc",
    "Primitives",
    "Memory",
    "Arena",
    "Buffer",
    "StringBuf",
    "Span",
    "String",
    "Bytes",
];

fn stdlib_dir() -> PathBuf {
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for _ in 0..4 {
        p = p.parent().expect("ancestor of ck_parser").to_path_buf();
    }
    p.join("tests").join("corpus").join("stdlib")
}

#[test]
fn every_stdlib_file_parses_with_zero_diagnostics() {
    let dir = stdlib_dir();
    for name in STDLIB_FILES {
        let path = dir.join(format!("{name}.ck"));
        let src = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        let parsed = parse(FileId(0), lex(FileId(0), &src));
        assert!(
            parsed.diagnostics.is_empty(),
            "`{}` parsed with diagnostics: {:#?}",
            name,
            parsed.diagnostics
        );
    }
}
