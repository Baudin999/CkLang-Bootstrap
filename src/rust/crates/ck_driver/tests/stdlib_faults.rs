//! The **stdlib-fault** gate: a broken standard library is reported as a broken
//! standard library, by every entry point, and never as a clean app.
//!
//! The defect this pins. `ckc check` printed `<app> is clean` while the stdlib it
//! had just compiled against was syntactically destroyed. Three filters in
//! `ck_driver::load` each attributed diagnostics by `starts_with(app_root)` and
//! dropped everything else: the stdlib's parse diagnostics were never collected
//! at all (`app_parse_diagnostics` was app-only), and any whole-closure loader /
//! effect / link diagnostic landing in a stdlib file was discarded when the
//! app's pool was grouped. Each filter is right for a *reconcile* — a unit
//! answers to its own `trap.md` — and together they were catastrophic as the
//! only rule.
//!
//! Why this outranks an ordinary bug. `CLAUDE.md` makes "probe before you
//! assert" a core law, and the probe recipe it prescribes **copies the stdlib
//! and edits it**. A false green there does not just hide one fault; it
//! invalidates the project's primary method of establishing what the compiler
//! refuses. It has already produced a finding that reached the owner: a probe
//! appended `fn tick(handler: Fn(Region, Int) -> Int, …)` to a copied `Floor.ck`
//! and was told "clean", when in truth the declaration had not parsed at all.
//!
//! So the gate feeds a deliberately damaged stdlib to each entry point and
//! asserts it fails, citing the stdlib file. It also asserts the *negative* —
//! that a pristine stdlib still reports the same app clean — because a fault
//! detector that fires always is just a broken compiler.
//!
//! Pure front-end (no container, no linker): the stdlib fault is settled before
//! anything is emitted, so this runs everywhere `cargo test` does.

use std::fs;
use std::path::{Path, PathBuf};

/// `<repo>/`, four parents up from this crate's `CARGO_MANIFEST_DIR`
/// (`<repo>/src/rust/crates/ck_driver`). Mirrors `tests/check.rs`.
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(4)
        .expect("repo root reachable from CARGO_MANIFEST_DIR")
        .to_path_buf()
}

fn pristine_stdlib() -> PathBuf {
    repo_root().join("tests").join("corpus").join("stdlib")
}

/// The stdlib unit whose damage the gate injects. Deliberately **not**
/// `Floor.ck`: the point is that ANY stdlib page failing to parse is fatal, and
/// naming the one page every slice edits would couple this gate to their churn.
const DAMAGED_UNIT: &str = "Log.ck";

/// Text that cannot lex or parse under any grammar this language will ever have.
const DAMAGE: &str = "\n\nfn @@@ totally not valid ((( \n";

/// A scratch directory removed on drop, so a failing assert cannot leave the
/// copied stdlib trees behind.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("ck-stdlib-faults-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create scratch dir");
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

/// Copy every file of `src` (one flat level — the stdlib is flat by L2) into
/// `dst`.
fn copy_dir_flat(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).expect("create stdlib copy dir");
    for entry in fs::read_dir(src).expect("read stdlib dir").flatten() {
        let path = entry.path();
        if path.is_file() {
            fs::copy(&path, dst.join(entry.file_name())).expect("copy stdlib file");
        }
    }
}

/// A copy of the corpus stdlib inside `scratch`, damaged when `damage` is set.
/// Returns the copy's root.
fn stdlib_copy(scratch: &Scratch, damage: bool) -> PathBuf {
    let root = scratch.path().join("stdlib");
    copy_dir_flat(&pristine_stdlib(), &root);
    let unit = root.join(DAMAGED_UNIT);
    let before = fs::read_to_string(&unit).expect("read the unit to damage");
    if damage {
        fs::write(&unit, format!("{before}{DAMAGE}")).expect("write the damaged unit");
        // Verify the edit LANDED. This is the lesson of the defect itself: the
        // probe that misled the owner drew its conclusion from an edit whose
        // effect it never confirmed. A gate that silently copied a pristine
        // file would assert the fault-detector fires and pass for the wrong
        // reason forever.
        let after = fs::read_to_string(&unit).expect("re-read the damaged unit");
        assert!(
            after.ends_with(DAMAGE),
            "the damage did not reach {}; the gate would be testing nothing",
            unit.display()
        );
    }
    root
}

/// A trivial, unimpeachably clean app: it is the STDLIB that must be blamed.
fn trivial_app(scratch: &Scratch) -> PathBuf {
    let dir = scratch.path().join("app");
    fs::create_dir_all(&dir).expect("create app dir");
    fs::write(
        dir.join("project.ck"),
        "mod Project\n\nconst name: String = \"stdlib_faults\";\nconst deps: List<String> = [];\n",
    )
    .expect("write manifest");
    fs::write(
        dir.join("Main.ck"),
        "mod Main\n\nfn main() -> Int {\n  0\n}\n",
    )
    .expect("write Main.ck");
    dir
}

/// The banner every stdlib-fault report must open with, so a reader can tell at
/// a glance that the fault is in the floor and not in their app. Matched on the
/// stable first line only — rewording the explanatory body must not break the
/// gate.
const BANNER_HEAD: &str = "ckc: STDLIB FAULT";

/// `ckc check` must REFUSE — never "is clean" — when the injected stdlib does
/// not itself compile, and must cite the offending stdlib file.
#[test]
fn ckc_check_refuses_over_a_damaged_stdlib() {
    let scratch = Scratch::new("check");
    let app = trivial_app(&scratch);
    let stdlib = stdlib_copy(&scratch, true);

    let text = ck_driver::check::project_text(&app, &stdlib, false, false, scratch.path());

    assert!(
        !text.clean,
        "a project compiled against a syntactically destroyed stdlib is not clean; \
         got stdout {:?}",
        text.stdout
    );
    assert!(
        !text.stdout.contains("is clean"),
        "the check must not report the app clean; stdout was {:?}",
        text.stdout
    );
    assert!(
        text.stderr.contains(BANNER_HEAD),
        "the report must name the STDLIB as the culprit, distinguishably from an \
         app error; stderr was:\n{}",
        text.stderr
    );
    assert!(
        text.stderr.contains(DAMAGED_UNIT),
        "the report must cite the offending stdlib file `{DAMAGED_UNIT}`; stderr was:\n{}",
        text.stderr
    );
}

/// The `--traps` projection is gated too. A `trap.md` reconciled against a
/// broken floor is a recorded lie, so the trap form refuses exactly as the
/// rendered form does rather than emitting blocks.
#[test]
fn ckc_check_traps_refuses_over_a_damaged_stdlib() {
    let scratch = Scratch::new("traps");
    let app = trivial_app(&scratch);
    let stdlib = stdlib_copy(&scratch, true);

    let text = ck_driver::check::project_text(&app, &stdlib, true, false, scratch.path());

    assert!(!text.clean, "the trap projection must refuse as well");
    assert!(
        text.stdout.is_empty(),
        "no trap block may be emitted over a broken floor; stdout was {:?}",
        text.stdout
    );
    assert!(
        text.stderr.contains(BANNER_HEAD),
        "stderr must carry the stdlib-fault banner; got:\n{}",
        text.stderr
    );
}

/// `ckc sizes` — the compile-side entry ([`ck_driver::compile::app_sizes`] via
/// `query::clean_closure`) — must fail rather than answer a size question about
/// a program whose floor did not parse. This is the shared
/// `render_closure_diagnostics` choke point that `run`, `--mem` and the
/// recursion pass go through, so covering it covers them.
#[test]
fn ckc_sizes_fails_over_a_damaged_stdlib() {
    let scratch = Scratch::new("sizes");
    let app = trivial_app(&scratch);
    let stdlib = stdlib_copy(&scratch, true);

    let result = ck_driver::compile::app_sizes(&app, &stdlib);

    let Err(error) = result else {
        panic!("`sizes` answered a size question against a stdlib that does not compile");
    };
    let rendered = error.to_string();
    assert!(
        rendered.contains(BANNER_HEAD),
        "the failure must name the STDLIB as the culprit; got:\n{rendered}"
    );
    assert!(
        rendered.contains(DAMAGED_UNIT),
        "the failure must cite `{DAMAGED_UNIT}`; got:\n{rendered}"
    );
}

/// The negative half, and the one that keeps the gate honest: the SAME app,
/// against an undamaged copy of the same stdlib, still checks clean and still
/// sizes. A fault detector that fires unconditionally would pass every assert
/// above while breaking the compiler for everyone.
#[test]
fn a_pristine_stdlib_still_reports_the_app_clean() {
    let scratch = Scratch::new("pristine");
    let app = trivial_app(&scratch);
    let stdlib = stdlib_copy(&scratch, false);

    let text = ck_driver::check::project_text(&app, &stdlib, false, false, scratch.path());
    assert!(
        text.clean,
        "an undamaged stdlib must not be reported as faulty; stderr was:\n{}",
        text.stderr
    );
    assert!(
        !text.stderr.contains(BANNER_HEAD),
        "no stdlib-fault banner may appear for a sound floor; stderr was:\n{}",
        text.stderr
    );
    assert!(
        ck_driver::compile::app_sizes(&app, &stdlib).is_ok(),
        "`sizes` must still answer against a sound floor"
    );
}

/// `ckc check <stdlib> --stdlib <stdlib>` puts the stdlib under test **as the
/// app**. Its files are then the app-owned ones and are reported through the
/// ordinary app channel, so the stdlib-fault channel must stay empty — or every
/// diagnostic would be reported twice, once as the app's and once as the
/// floor's.
#[test]
fn the_stdlib_as_its_own_app_reports_through_the_app_channel_only() {
    let scratch = Scratch::new("selfcheck");
    let stdlib = stdlib_copy(&scratch, true);

    let text = ck_driver::check::project_text(&stdlib, &stdlib, false, false, scratch.path());

    assert!(
        !text.clean,
        "the damaged stdlib is not clean under self-check"
    );
    assert!(
        !text.stderr.contains(BANNER_HEAD),
        "checking the stdlib AS the app is an ordinary app check, not a floor \
         fault; stderr was:\n{}",
        text.stderr
    );
    assert!(
        text.stderr.contains(DAMAGED_UNIT),
        "the self-check must still report the damaged unit; stderr was:\n{}",
        text.stderr
    );
}
