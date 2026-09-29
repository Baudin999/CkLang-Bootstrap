//! The `composes` clause is name-checked at an APP declaration and silent in a
//! STDLIB page — and that difference is a POSITION, not a missing pass.
//!
//! `tests/capability/an_unknown_composes_trait_name_refuses` pins the app half:
//! `composes NoSuchTrait` on a `newtype` fires **E0753**, "does not name a trait
//! in scope — only a declared `trait` can be composed". The stdlib half has no
//! `.cktest` spelling at all: the capability harness materializes app pages
//! into a temp project and injects `tests/corpus/stdlib` as the dependency, so
//! a cell can never author a *stdlib* page. That is why this fact lives in Rust
//! and nowhere else — not because it deserves a private home, but because the
//! matrix has no cell for it to occupy.
//!
//! What is measured (probed 2026-08-15): the real `tests/corpus/stdlib` is copied,
//! `NoSuchTrait` is appended to `String`'s `composes` clause, and an ordinary
//! app checked against that doctored stdlib reports **zero** diagnostics. A
//! stdlib may therefore compose a name that is a trait nowhere and no app ever
//! learns.
//!
//! The silence is an ATTRIBUTION boundary, not an absent check — and this test
//! proves that rather than asserting it, with two contrast arms that must both
//! see E0753 for the silence assertion to mean anything:
//!
//! 1. the same `composes NoSuchTrait` spelling in an APP page against the
//!    pristine stdlib — so "zero diagnostics" is a claim about the position and
//!    not about E0753 having quietly ceased to exist;
//! 2. the DOCTORED stdlib passed as its own app root (`app == stdlib`, the case
//!    `ck_driver::load::closure_load` documents as "when `app_root ==
//!    stdlib_root` the stdlib **is** the app under test") — the identical bytes
//!    that were silent in arm 1's dependency
//!    position fire E0753 here. The checker walks the stdlib page either way;
//!    only the app-owned filter on the way out differs.
//!
//! This test MOVES the day the stdlib is checked as ordinary CkLang under
//! Law 5. There is no third verdict available then: the stdlib is not a
//! privileged unit, so the lawful outcome for a stdlib page is the same E0753
//! an app page gets, and the first assertion below flips from `is_empty()` to
//! `contains E0753` in the same commit as the fix.

use std::fs;
use std::path::{Path, PathBuf};

/// `String`'s declaration in `tests/corpus/stdlib/Types.ck`, matched EXACTLY.
///
/// Asserted present before the edit so stdlib drift fails this test loudly and
/// at the line that moved, rather than silently doctoring nothing and then
/// "proving" a silence that came from an unpatched file.
const STRING_DECL: &str = "newtype String<size: Size> = (| position: usize, len: usize |) \
                           composes Sized<String, size>, Equals, Ord, Show, Concat";

/// The name that is a trait nowhere in the closure — the same spelling the app
/// cell uses, so the two positions differ in nothing but where they are written.
const UNKNOWN_TRAIT: &str = "NoSuchTrait";

#[test]
fn an_unknown_composed_trait_is_silent_in_a_stdlib_page() {
    let root = repo_root();
    let pristine = root.join("tests").join("corpus").join("stdlib");
    let scratch = Scratch::new("ck-stdlib-composes-silence");

    // The doctored stdlib: a byte-for-byte copy with `, NoSuchTrait` appended
    // to `String`'s clause and nothing else touched.
    let doctored = scratch.path().join("stdlib");
    copy_tree(&pristine, &doctored);
    doctor_string_decl(&doctored.join("Types.ck"));

    // An app with nothing in it but an exit code — every diagnostic reported
    // for it can only have come from the stdlib.
    let trivial = scratch.path().join("trivial");
    write_app(&trivial, "trivial", "mod Main\n\nfn main() -> Int { 42 }\n");

    let codes = check_codes(&trivial, &doctored);
    assert!(
        codes.is_empty(),
        "an app checked against a stdlib whose `String` composes `{UNKNOWN_TRAIT}` \
         reported {n} diagnostic(s): {codes:?}. If E0753 is among them the stdlib \
         position is now checked — that is the Law 5 fix, and this test's first \
         assertion becomes `contains E0753` in the same commit.",
        n = codes.len()
    );

    // Contrast 1 — the same spelling one position over, against the UNdoctored
    // stdlib. Without this the silence above would also be satisfied by E0753
    // having been deleted.
    let app = scratch.path().join("app");
    write_app(
        &app,
        "app",
        &format!(
            "mod Main\n\nnewtype Wrap = (| a: usize |) composes {UNKNOWN_TRAIT}\n\n\
             fn main() -> Int {{ 42 }}\n"
        ),
    );
    let codes = check_codes(&app, &pristine);
    assert!(
        codes.iter().any(|c| c == "E0753"),
        "`composes {UNKNOWN_TRAIT}` in an APP page must still fire E0753; the \
         check reported {codes:?}. The silence asserted above is a claim about \
         the stdlib POSITION, and it is worthless if the diagnostic itself is gone."
    );

    // Contrast 2 — the doctored stdlib as its own app root. Same bytes as the
    // first arm, opposite verdict: the pass runs, the diagnostic is produced,
    // and it is the app-owned attribution that drops it when the same page is a
    // dependency instead of the unit under test.
    let codes = check_codes(&doctored, &doctored);
    assert!(
        codes.iter().any(|c| c == "E0753"),
        "the doctored stdlib checked AS the app must fire E0753 on its own \
         `composes {UNKNOWN_TRAIT}`; the check reported {codes:?}. If it does not, \
         the silence in the first arm is a missing CHECK rather than an \
         attribution boundary, and this file's doc comment is wrong."
    );
}

/// The gate that READS the stdlib's own clauses. The dependency position drops
/// this unit's diagnostics (the test above proves it with doctored bytes), so
/// without a self-root check the `composes Equals, Ord, Show, Concat` entries
/// on `Types.ck`'s value types would be claims no gate reads — which is exactly
/// the state that got them deleted for an afternoon on 2026-08-15 before the
/// attribution boundary was understood. Checked as its own root
/// (`app == stdlib`), the live stdlib surfaces every diagnostic it produces,
/// and it must have none: this is the machine behind Types.ck's "the SELF-ROOT
/// check vouches for this line".
#[test]
fn the_live_stdlib_checks_clean_as_its_own_root() {
    let pristine = repo_root().join("tests").join("corpus").join("stdlib");
    let codes = check_codes(&pristine, &pristine);
    assert!(
        codes.is_empty(),
        "`tests/corpus/stdlib` checked as its own root reported {n} diagnostic(s): \
         {codes:?}. The dependency position would have swallowed these — every \
         one is a claim in the stdlib that no app check ever vouched for. Fix \
         the stdlib; do not weaken this gate.",
        n = codes.len()
    );
}

/// The diagnostic codes `ckc check` raises for `app` with `stdlib` injected —
/// the same entry point the capability harness reads its `typecheck:` line from,
/// so both instruments answer with the identical multiset.
fn check_codes(app: &Path, stdlib: &Path) -> Vec<String> {
    let (_, files) = ck_driver::app::closure_check_diagnostics(app, stdlib);
    files
        .iter()
        .flat_map(|(_, _, diags)| diags.iter().map(|d| d.code.to_owned()))
        .collect()
}

/// Append `, NoSuchTrait` to `String`'s `composes` clause, refusing to proceed
/// if the declaration is not where this test expects it.
fn doctor_string_decl(types_ck: &Path) {
    let src =
        fs::read_to_string(types_ck).unwrap_or_else(|e| panic!("read {}: {e}", types_ck.display()));
    let hits = src.lines().filter(|l| l.trim_end() == STRING_DECL).count();
    assert_eq!(
        hits,
        1,
        "expected EXACTLY one line reading\n  {STRING_DECL}\nin {} — found {hits}. \
         The stdlib's `String` declaration moved; re-probe the clause and update \
         `STRING_DECL`, because a doctoring edit that matches nothing would let \
         this test pass on an unpatched file.",
        types_ck.display()
    );
    let patched: Vec<String> = src
        .lines()
        .map(|l| {
            if l.trim_end() == STRING_DECL {
                format!("{l}, {UNKNOWN_TRAIT}")
            } else {
                l.to_owned()
            }
        })
        .collect();
    fs::write(types_ck, patched.join("\n") + "\n")
        .unwrap_or_else(|e| panic!("write {}: {e}", types_ck.display()));
}

/// Write a project directory: the `project.ck` manifest plus one `Main.ck`.
fn write_app(dir: &Path, name: &str, main: &str) {
    fs::create_dir_all(dir).unwrap_or_else(|e| panic!("create {}: {e}", dir.display()));
    let manifest = format!(
        "mod Project\n\nconst name: String = \"{name}\";\nconst deps: List<String> = [];\n"
    );
    fs::write(dir.join("project.ck"), manifest).expect("write project.ck");
    fs::write(dir.join("Main.ck"), main).expect("write Main.ck");
}

/// Copy a source tree file by file. The stdlib is a flat directory of `.ck` /
/// `.ckh` pages today; the recursion costs one line and means a future
/// subdirectory does not silently go missing from the copy.
fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap_or_else(|e| panic!("create {}: {e}", to.display()));
    let entries = fs::read_dir(from).unwrap_or_else(|e| panic!("read dir {}: {e}", from.display()));
    for entry in entries.flatten() {
        let src = entry.path();
        let dst = to.join(entry.file_name());
        if src.is_dir() {
            copy_tree(&src, &dst);
        } else {
            fs::copy(&src, &dst).unwrap_or_else(|e| panic!("copy {}: {e}", src.display()));
        }
    }
}

/// A temp directory removed on drop — including when an assertion unwinds, so a
/// failing run leaves nothing behind either. Same shape as `capability.rs`'s
/// `TempApp`, and manual for the same reason: no `tempfile` dependency.
struct Scratch(PathBuf);

impl Scratch {
    fn new(stem: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("{stem}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("create {}: {e}", dir.display()));
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The repo root: `CARGO_MANIFEST_DIR` is `<repo>/src/rust/crates/ck_driver`.
fn repo_root() -> PathBuf {
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for _ in 0..4 {
        p = p.parent().expect("repo root").to_path_buf();
    }
    p
}
