//! The loader (L1/L2) over the real example apps in `tests/corpus/`, read
//! through [`DiskFs`].
//!
//! Each corpus folder is its own root project — its own `project.ck`, its own
//! module tree — and is loaded **independently**: no module from one app may
//! bleed into another's closure. This is the on-disk counterpart to the
//! `MemFs`-driven unit tests in the crate, exercising the *same* discovery /
//! pairing / manifest code against a real directory walk.
//!
//! The assertions are structural (the loader's L1/L2 contract): every app
//! loads with zero loader diagnostics and exactly its expected module set.
//! Full name resolution is deliberately *not* asserted here — the corpus
//! references the not-yet-modeled stdlib and carries a planted effect defect,
//! both of which belong to later passes, not the loader.

use std::collections::BTreeSet;
use std::path::PathBuf;

use ck_load::{DiskFs, LoadedProject, load_project};

/// Repo-root-relative `tests/corpus`. `CARGO_MANIFEST_DIR` is
/// `<repo>/src/rust/crates/ck_load`; the corpus is four levels up.
fn corpus_dir() -> PathBuf {
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for _ in 0..4 {
        p = p.parent().expect("ancestor of ck_load").to_path_buf();
    }
    p.join("tests").join("corpus")
}

fn module_set(loaded: &LoadedProject) -> BTreeSet<String> {
    loaded
        .module_files()
        .filter_map(|f| f.module_name().map(str::to_owned))
        .collect()
}

fn expect<const N: usize>(app: &str, modules: [&str; N]) {
    let root = corpus_dir().join(app);
    let loaded = load_project(&DiskFs::new(), &root, None);
    assert!(
        loaded.diagnostics.is_empty(),
        "`{app}` should load with no loader diagnostics, got: {:?}",
        loaded.diagnostics
    );
    let expected: BTreeSet<String> = modules.iter().map(|s| (*s).to_owned()).collect();
    assert_eq!(module_set(&loaded), expected, "`{app}` module set");
}

#[test]
fn greeter_loads_as_a_single_module_project() {
    expect("greeter", ["Main"]);
}

#[test]
fn route_pairs_its_two_headers_and_loads_three_modules() {
    // Parser.ckh+Parser.ck and Route.ckh+Route.ck each pair into one module;
    // Main.ck is the lone entry actor.
    expect("route", ["Main", "Parser", "Route"]);
}

#[test]
fn todo_loads_its_three_modules() {
    // The actor-native store: domain (`Todo`), store + `Cmd` (`Tasks`), entry
    // (`Main`).
    expect("todo", ["Main", "Tasks", "Todo"]);
}

#[test]
fn todo_effect_loads_its_four_modules() {
    // The same store behind a capability: domain (`Todo`), the `TaskStore` effect
    // (`Store`), the in-memory provider (`TodoMem`), the app (`Main`).
    expect("todo_effect", ["Main", "Store", "Todo", "TodoMem"]);
}

#[test]
fn apps_do_not_bleed_into_each_other() {
    // Loaded independently, `greeter`'s closure contains only its own module —
    // none of `route`'s (`Parser`) or `todo`'s (`Tasks`).
    let greeter = load_project(&DiskFs::new(), &corpus_dir().join("greeter"), None);
    let names = module_set(&greeter);
    assert!(names.contains("Main"));
    assert!(
        !names.contains("Parser") && !names.contains("Tasks"),
        "no cross-app bleed: {names:?}"
    );
}

/// L6 on disk: the same `DiskFs` walk, now with `tests/corpus/stdlib/`
/// injected as the implicit always-present unit (the old link mode's stdlib
/// during the freestanding migration, `docs/stdlib.md` §8). The app's own modules
/// and the whole stdlib floor (`Memory`, `Panic`, `Assert`, …) share one
/// closure — the structural precondition for the floor refs (`Memory::*`,
/// `Panic`) to cross-module-resolve. Resolution itself is asserted by the
/// `ck_cktest` end-to-end fixture; here the loader's contract is the merged
/// module set.
#[test]
fn stdlib_injects_into_a_corpus_apps_closure() {
    let stdlib = corpus_dir().join("stdlib");
    let loaded = load_project(&DiskFs::new(), &corpus_dir().join("todo"), Some(&stdlib));
    assert!(
        loaded.diagnostics.is_empty(),
        "`todo` + stdlib should load with no loader diagnostics, got: {:?}",
        loaded.diagnostics
    );
    let names = module_set(&loaded);
    // The app's own modules…
    assert!(
        names.contains("Main") && names.contains("Todo") && names.contains("Tasks"),
        "the app's modules are present: {names:?}",
    );
    // …alongside the injected floor (the live stdlib's units, FS8).
    for floor in ["Memory", "Panic", "Assert", "Arena", "Supervisor"] {
        assert!(
            names.contains(floor),
            "stdlib `{floor}` joined the closure: {names:?}",
        );
    }
}
