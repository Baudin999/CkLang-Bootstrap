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
use ck_driver::matcher_eval::{build_matcher_and_claims, build_matcher_harness};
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

/// The grouped `Money<USD>` spelling `$1,000.50` — the one `Types.ck` writes
/// beside the claim — and its continental twin `€1.000,50` lex as ONE lexeme
/// each and fold to the same minor units.
///
/// `,` is not an ordinary body byte: the scan would end one byte in. It IS a
/// character both money claims' OWN patterns name — USD's grouping separator
/// (`digit+ sep ','`), EUR's decimal point — so the window crosses it for those
/// claims and no other. The two are separate claims (no blanket impl over the
/// currency family) and the separator roles are swapped, so both are asserted.
///
/// This is the only witness for the FOLDED VALUE:
/// `money_{usd_grouped,eur}_literal_does_not_lex` reach exit 42, but `.value` on
/// a tag-parameterised newtype does not lower, so CkLang cannot read the minor
/// units back.
#[test]
fn a_grouped_money_literal_lexes_whole_and_folds_past_its_separator() {
    let stdlib = stdlib_root();
    // The FOLD needs the unified builder's table, not `settle_stdlib_claims`':
    // only there do the claims' `from_literal` `FnId`s and the harness provider
    // share one interner (debt #72), which is what the compile path hands the
    // matcher.
    let (harness, table, _) = build_matcher_and_claims(&stdlib);
    let matcher = ClaimMatcher::new(&table, &harness);

    for (spelling, type_key) in [("$1,000.50", "Money<USD>"), ("€1.000,50", "Money<EUR>")] {
        let app = TempApp::new(&format!("mod App\nfn main() -> Int {{ {spelling} }}\n"));
        let loaded = load_project_with_matcher(&DiskFs::new(), app.root(), Some(&stdlib), &matcher);
        let app_file = loaded
            .module_files()
            .find(|f| f.path.starts_with(app.root()))
            .expect("the app module loaded");

        assert_eq!(
            app_file.typed_literals.len(),
            1,
            "{spelling} is one exotic literal"
        );
        let rec = app_file.typed_literals[0];
        let text = &app_file.src[rec.span.start.0 as usize..rec.span.end.0 as usize];
        assert_eq!(text, spelling, "the TypedLit spans the WHOLE lexeme");

        let claim = &table.claims()[rec.claim as usize];
        assert_eq!(claim.type_key, type_key);
        assert_eq!(
            matcher.fold(text, claim),
            Some(100_050),
            "{spelling}: the grouping separator is stripped by the decode, then \
             `(whole * 100) + cents`"
        );
    }
}

/// The widened window does not eat the delimiter after it. `[$1.50, $2.50]`
/// offers the USD claim `1.50,` first — the `,` its pattern named — the pattern
/// refuses it, and `1.50` is next. Two literals, neither carrying a comma.
///
/// Without the descending walk over the widened tail, admitting `,` at all would
/// have silently un-lexed every money literal that stands before one, which is
/// every money literal in an aggregate (`money_literal_in_a_record_field`).
#[test]
fn a_money_literal_before_a_comma_still_ends_at_the_comma() {
    let stdlib = stdlib_root();
    let (table, _) = settle_stdlib_claims(&stdlib);
    let harness = build_matcher_harness(&stdlib);
    let matcher = ClaimMatcher::new(&table, &harness);

    let app = TempApp::new("mod App\nfn main() -> Int { [$1.50, $2.50] 0 }\n");
    let loaded = load_project_with_matcher(&DiskFs::new(), app.root(), Some(&stdlib), &matcher);
    let app_file = loaded
        .module_files()
        .find(|f| f.path.starts_with(app.root()))
        .expect("the app module loaded");

    let spelled: Vec<&str> = app_file
        .typed_literals
        .iter()
        .map(|r| &app_file.src[r.span.start.0 as usize..r.span.end.0 as usize])
        .collect();
    assert_eq!(spelled, ["$1.50", "$2.50"]);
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
