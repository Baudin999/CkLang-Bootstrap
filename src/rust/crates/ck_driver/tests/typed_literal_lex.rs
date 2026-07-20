//! The **front-end integration gate** for slice 8d-i (`plan_literals` §5): the
//! whole exotic-literal LEX path, driven by the REAL CkLang matcher.
//!
//! It settles the live stdlib's `LiteralClaims` (`Types.ck` + `LiteralDSL.ck`),
//! builds the bounded-evaluator harness ONCE, wraps them in the driver's
//! `ClaimMatcher`, and loads a freestanding app carrying `#12121200` through
//! `ck_load::load_project_with_matcher`. It asserts the app file's `TypedLit`
//! side-record is populated, spans exactly `#12121200`, and its claim resolves
//! to the `Color` newtype's `TypeId` — proving settle → build-matcher → app-lex
//! (the chicken-and-egg resolution) end to end. The `from_literal` fold to an
//! `iconst` is slice 8d-ii; until then such a literal lowers fail-soft.

use std::path::{Path, PathBuf};

use ck_driver::compile::literal_claims::settle_stdlib_claims;
use ck_driver::literal_lex::ClaimMatcher;
use ck_driver::matcher_eval::build_matcher_harness;
use ck_load::{DiskFs, load_project_with_matcher};

/// A `#12121200` (Color, alpha present) in an app `fn main` lexes to ONE
/// `TypedLit` side-record whose claim is `Color`.
#[test]
fn color_literal_lexes_to_a_typed_lit_side_record() {
    let stdlib = stdlib_root();
    let (table, _settle_diags) = settle_stdlib_claims(&stdlib);
    assert!(
        !table.claims().is_empty(),
        "the live stdlib settles its Literal claims"
    );
    let harness = build_matcher_harness(&stdlib);
    let matcher = ClaimMatcher::new(&table, &harness);

    let app = TempApp::new("mod App\nfn main() -> Int { #12121200 }\n");
    let loaded = load_project_with_matcher(&DiskFs::new(), app.root(), Some(&stdlib), &matcher);

    // The app-owned file carries exactly one claimed literal; the stdlib files
    // (content-free lexed) carry none.
    let app_file = loaded
        .module_files()
        .find(|f| f.path.starts_with(app.root()))
        .expect("the app module loaded");
    assert_eq!(
        app_file.typed_literals.len(),
        1,
        "one exotic literal in the app `fn main`"
    );
    let rec = app_file.typed_literals[0];
    let text = &app_file.src[rec.span.start.0 as usize..rec.span.end.0 as usize];
    assert_eq!(text, "#12121200", "the TypedLit spans the whole lexeme");

    // The claim index resolves, through the settled table, to the `Color`
    // newtype — a registered type, so the literal self-types (not fail-soft).
    let claim = &table.claims()[rec.claim as usize];
    assert_eq!(claim.type_key, "Color");
    assert!(
        claim.type_id.is_some(),
        "the Color claim resolved its newtype TypeId"
    );

    // No stdlib file claims an exotic literal (they hold only `impl` claims, no
    // exotic-literal expressions) — the matcher is app-only.
    for f in loaded.module_files() {
        if !f.path.starts_with(app.root()) {
            assert!(
                f.typed_literals.is_empty(),
                "stdlib file {} lexed content-free",
                f.path.display()
            );
        }
    }
}

/// A throwaway on-disk app directory holding one `main.ck`, cleaned on drop.
struct TempApp {
    root: PathBuf,
}

impl TempApp {
    fn new(main_src: &str) -> Self {
        let unique = format!(
            "ck-typedlit-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        );
        let root = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(&root).expect("create temp app dir");
        std::fs::write(root.join("main.ck"), main_src).expect("write main.ck");
        Self { root }
    }

    fn root(&self) -> &Path {
        &self.root
    }
}

impl Drop for TempApp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// The live stdlib closure root, `tests/corpus/stdlib` (four parents above this
/// crate's manifest dir), mirroring `matcher_eval_run`.
fn stdlib_root() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut ancestors = manifest.ancestors();
    for _ in 0..4 {
        let _ = ancestors.next();
    }
    ancestors
        .next()
        .expect("repo root reachable")
        .join("tests")
        .join("corpus")
        .join("stdlib")
}
