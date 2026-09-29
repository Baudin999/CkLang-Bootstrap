//! The loader's unit tests (`super`) — the L1/L2 root/manifest/discovery walk
//! over an in-memory tree. Split out of `loader.rs` for the R3 file-LoC cap,
//! on the `desugar/tests.rs` precedent.

use super::*;
use crate::MemFs;

/// Codes of all diagnostics, sorted — a stable comparison key.
fn codes(p: &LoadedProject) -> Vec<&'static str> {
    let mut c: Vec<&'static str> = p.diagnostics.iter().map(|d| d.code).collect();
    c.sort_unstable();
    c
}

/// The `mod`-named module files the loader DISCOVERED, sorted by source path.
/// The entry's `project.ck` is linked too, as `Project`, but it is read as the
/// manifest rather than discovered; [`entry_manifest_is_the_module_project`]
/// is its own test.
fn module_names(p: &LoadedProject) -> Vec<String> {
    let mut names: Vec<String> = p
        .module_files()
        .filter(|f| matches!(f.kind, LoadedKind::Module { .. }))
        .filter_map(|f| module_header_name(&f.tree, &f.src).map(|(n, _)| n))
        .collect();
    names.sort();
    names
}

fn manifest(name: &str, deps: &str) -> String {
    format!("mod Project\nconst name: String = \"{name}\";\nconst deps: List<String> = [{deps}];\n")
}

/// One page declaring an actor with a receive set — the only shape that
/// registers a tick, so the only one whose generated text carries the
/// interval.
const TICKER: &str = "mod Main\n\nrecord Inc {}\n\nactor Main {\n  let mut n: u8 = 0::u8;\n  \
                      fn spawn() -> Unit {}\n  fn receive<Inc>(m: Inc) -> Unit {}\n}\n";

/// The generated `Floor::tick` registration's interval argument, read off
/// the desugared page — what the setting actually has to move.
fn registered_interval(p: &LoadedProject) -> Option<String> {
    let f = p.module_files().find(|f| f.src.contains("Floor::tick("))?;
    let tail = f
        .src
        .split("Floor::tick(ck_beat, ckcell, id::Int, ")
        .nth(1)?;
    Some(tail.split(')').next()?.to_owned())
}

/// The manifest's `tickInterval` is optional: absent, the drive registers
/// at the 1 ms default (owner ruling 2026-08-12).
#[test]
fn an_absent_tick_interval_is_the_default() {
    let fs: MemFs = [
        ("/app/project.ck", manifest("app", "")),
        ("/app/Main.ck", TICKER.to_owned()),
    ]
    .into_iter()
    .collect();
    let p = load_project(&fs, Path::new("/app"), None);
    assert!(codes(&p).is_empty());
    assert_eq!(
        registered_interval(&p).as_deref(),
        Some(crate::DEFAULT_TICK_INTERVAL_NS.to_string().as_str())
    );
}

/// A declared interval reaches the generated registration — threaded in as
/// configuration from the manifest the loader already reads, never fetched
/// by the per-file desugar from another page.
#[test]
fn a_declared_tick_interval_reaches_the_generated_registration() {
    let mut m = manifest("app", "");
    m.push_str("const tickInterval: Int = 250000;\n");
    let fs: MemFs = [("/app/project.ck", m), ("/app/Main.ck", TICKER.to_owned())]
        .into_iter()
        .collect();
    let p = load_project(&fs, Path::new("/app"), None);
    assert!(codes(&p).is_empty());
    assert_eq!(registered_interval(&p).as_deref(), Some("250000"));
}

/// Below the floor a park is not a park (the flat ~52 µs `nanosleep`
/// overshoot), so the setting is refused rather than quietly clamped — and
/// the refusal leaves the default in place, so nothing downstream sees a
/// spin interval. Zero rides the same comparison; there is no second rule.
#[test]
fn a_tick_interval_below_the_floor_is_e0605() {
    for bad in ["0", "50000", "99999"] {
        let m = format!("{}const tickInterval: Int = {bad};\n", manifest("app", ""));
        let fs: MemFs = [("/app/project.ck", m), ("/app/Main.ck", TICKER.to_owned())]
            .into_iter()
            .collect();
        let p = load_project(&fs, Path::new("/app"), None);
        assert_eq!(codes(&p), ["E0605"], "`tickInterval = {bad}` is a spin");
        assert_eq!(
            registered_interval(&p).as_deref(),
            Some(crate::DEFAULT_TICK_INTERVAL_NS.to_string().as_str()),
            "a refused setting must not also be installed"
        );
    }
    // The floor itself is legal — the bound is `<`, not `<=`.
    let ok = format!(
        "{}const tickInterval: Int = {};\n",
        manifest("app", ""),
        crate::MIN_TICK_INTERVAL_NS
    );
    let fs: MemFs = [("/app/project.ck", ok), ("/app/Main.ck", TICKER.to_owned())]
        .into_iter()
        .collect();
    assert!(codes(&load_project(&fs, Path::new("/app"), None)).is_empty());
}

/// The setting is the ENTRY project's. A dependency declaring its own does
/// not re-time the app that pulled it in — one program, one period.
#[test]
fn a_dependencys_tick_interval_does_not_re_time_the_app() {
    let mut dep = manifest("lib", "");
    dep.push_str("const tickInterval: Int = 7000000;\n");
    let fs: MemFs = [
        ("/app/project.ck", manifest("app", "\"../lib\"")),
        ("/app/Main.ck", TICKER.to_owned()),
        ("/lib/project.ck", dep),
    ]
    .into_iter()
    .collect();
    let p = load_project(&fs, Path::new("/app"), None);
    assert!(codes(&p).is_empty());
    assert_eq!(
        registered_interval(&p).as_deref(),
        Some(crate::DEFAULT_TICK_INTERVAL_NS.to_string().as_str())
    );
}

#[test]
fn loads_a_flat_root_project() {
    let fs: MemFs = [
        ("/app/project.ck", manifest("app", "")),
        (
            "/app/Main.ck",
            "mod Main\nfn run() -> Int { 0 }\n".to_owned(),
        ),
    ]
    .into_iter()
    .collect();
    let loaded = load_project(&fs, Path::new("/app"), None);
    assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
    assert_eq!(module_names(&loaded), ["Main"]);
}

#[test]
fn prefers_src_subtree_over_root() {
    // With a `src/`, root-level `.ck` files are not this unit's modules.
    let fs: MemFs = [
        ("/app/project.ck", manifest("app", "")),
        ("/app/Stray.ck", "mod Stray\n".to_owned()),
        ("/app/src/Main.ck", "mod Main\n".to_owned()),
    ]
    .into_iter()
    .collect();
    let loaded = load_project(&fs, Path::new("/app"), None);
    assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
    assert_eq!(
        module_names(&loaded),
        ["Main"],
        "root Stray.ck is not discovered"
    );
}

#[test]
fn excludes_manifest_and_config_files() {
    let fs: MemFs = [
        ("/app/project.ck", manifest("app", "")),
        ("/app/config.dev.ck", "mod Project\n".to_owned()),
        ("/app/Main.ck", "mod Main\n".to_owned()),
    ]
    .into_iter()
    .collect();
    let loaded = load_project(&fs, Path::new("/app"), None);
    assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
    assert_eq!(module_names(&loaded), ["Main"]);
}

#[test]
fn entry_manifest_is_the_module_project() {
    // Only the ENTRY's manifest joins the closure: the dependency's is read
    // for its `deps` and stays out, or two units would both be `Project`.
    let fs: MemFs = [
        ("/app/project.ck", manifest("app", "\"../lib\"")),
        ("/app/Main.ck", "mod Main\n".to_owned()),
        ("/lib/project.ck", manifest("lib", "")),
        ("/lib/Lib.ck", "mod Lib\n".to_owned()),
    ]
    .into_iter()
    .collect();
    let loaded = load_project(&fs, Path::new("/app"), None);
    let linked: Vec<(&Path, LoadedKind)> = loaded
        .module_files()
        .filter(|f| f.kind == LoadedKind::Project)
        .map(|f| (f.path.as_path(), f.kind))
        .collect();
    assert_eq!(
        linked,
        [(Path::new("/app/project.ck"), LoadedKind::Project)]
    );
    let dep = loaded
        .files
        .iter()
        .find(|f| f.path == Path::new("/lib/project.ck"));
    assert_eq!(dep.map(|f| f.kind), Some(LoadedKind::Manifest));
}

#[test]
fn filename_disagreeing_with_mod_name_is_e0603() {
    let fs: MemFs = [
        ("/app/project.ck", manifest("app", "")),
        ("/app/Widget.ck", "mod Gadget\n".to_owned()),
    ]
    .into_iter()
    .collect();
    let loaded = load_project(&fs, Path::new("/app"), None);
    assert_eq!(codes(&loaded), ["E0603"]);
}

#[test]
fn header_with_fn_and_no_impl_is_e0404() {
    let fs: MemFs = [
        ("/app/project.ck", manifest("app", "")),
        ("/app/Geo.ckh", "mod Geo\nfn area() -> Int\n".to_owned()),
    ]
    .into_iter()
    .collect();
    let loaded = load_project(&fs, Path::new("/app"), None);
    assert_eq!(codes(&loaded), ["E0404"]);
}

#[test]
fn header_of_pure_types_without_impl_is_ok() {
    let fs: MemFs = [
        ("/app/project.ck", manifest("app", "")),
        (
            "/app/Types.ckh",
            "mod Types\nrecord Point { x: Int, y: Int }\n".to_owned(),
        ),
    ]
    .into_iter()
    .collect();
    let loaded = load_project(&fs, Path::new("/app"), None);
    assert!(
        loaded.diagnostics.is_empty(),
        "no impl needed: {:?}",
        loaded.diagnostics
    );
}

#[test]
fn lone_impl_without_header_is_ok() {
    // No public surface — every declaration private. Legal, no E0404.
    let fs: MemFs = [
        ("/app/project.ck", manifest("app", "")),
        (
            "/app/Helpers.ck",
            "mod Helpers\nfn helper() -> Int { 1 }\n".to_owned(),
        ),
    ]
    .into_iter()
    .collect();
    let loaded = load_project(&fs, Path::new("/app"), None);
    assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
}

#[test]
fn paired_header_and_impl_is_ok() {
    let fs: MemFs = [
        ("/app/project.ck", manifest("app", "")),
        ("/app/Geo.ckh", "mod Geo\nfn area() -> Int\n".to_owned()),
        (
            "/app/Geo.ck",
            "mod Geo\nfn area() -> Int { 0 }\n".to_owned(),
        ),
    ]
    .into_iter()
    .collect();
    let loaded = load_project(&fs, Path::new("/app"), None);
    assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
    assert_eq!(module_names(&loaded), ["Geo", "Geo"], "both files load");
}

#[test]
fn absent_dependency_is_e0604() {
    let fs: MemFs = [
        ("/app/project.ck", manifest("app", "\"../missing\"")),
        ("/app/Main.ck", "mod Main\n".to_owned()),
    ]
    .into_iter()
    .collect();
    let loaded = load_project(&fs, Path::new("/app"), None);
    assert_eq!(codes(&loaded), ["E0604"]);
}

#[test]
fn present_dependency_loads_into_the_closure() {
    // `../lib` is a sibling project; its module joins the closure.
    let fs: MemFs = [
        ("/app/project.ck", manifest("app", "\"../lib\"")),
        ("/app/Main.ck", "mod Main\n".to_owned()),
        ("/lib/project.ck", manifest("lib", "")),
        (
            "/lib/Util.ck",
            "mod Util\nfn id() -> Int { 0 }\n".to_owned(),
        ),
    ]
    .into_iter()
    .collect();
    let loaded = load_project(&fs, Path::new("/app"), None);
    assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
    assert_eq!(
        module_names(&loaded),
        ["Main", "Util"],
        "closure spans both units"
    );
}

#[test]
fn find_root_walks_up_to_the_manifest() {
    let fs: MemFs = [
        ("/app/project.ck", manifest("app", "")),
        ("/app/src/Main.ck", "mod Main\n".to_owned()),
    ]
    .into_iter()
    .collect();
    let root = find_root(&fs, Path::new("/app/src"));
    assert_eq!(root.as_deref(), Some(Path::new("/app")));
}

#[test]
fn dependency_cycle_loads_each_unit_once() {
    // A → B → A: the visited-set stops the recursion; no duplicate modules.
    let fs: MemFs = [
        ("/a/project.ck", manifest("a", "\"../b\"")),
        ("/a/A.ck", "mod A\n".to_owned()),
        ("/b/project.ck", manifest("b", "\"../a\"")),
        ("/b/B.ck", "mod B\n".to_owned()),
    ]
    .into_iter()
    .collect();
    let loaded = load_project(&fs, Path::new("/a"), None);
    assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
    assert_eq!(module_names(&loaded), ["A", "B"], "each unit loaded once");
}

// -- L6: stdlib unit injection -----------------------------------------

/// A minimal one-module stdlib at `/std`: an `Alloc` module the floor refs
/// resolve against, plus its own `project.ck`.
fn stdlib_fs(into: &mut Vec<(&'static str, String)>) {
    into.push(("/std/project.ck", manifest("stdlib", "")));
    into.push((
        "/std/Alloc.ck",
        "mod Alloc\nfn size_of() -> Int { 0 }\n".to_owned(),
    ));
}

#[test]
fn injected_stdlib_joins_the_closure() {
    let mut entries = vec![
        ("/app/project.ck", manifest("app", "")),
        ("/app/Main.ck", "mod Main\n".to_owned()),
    ];
    stdlib_fs(&mut entries);
    let fs: MemFs = entries.into_iter().collect();

    let loaded = load_project(&fs, Path::new("/app"), Some(Path::new("/std")));
    assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
    assert_eq!(
        module_names(&loaded),
        ["Alloc", "Main"],
        "the stdlib `Alloc` module pours into the project closure",
    );
}

#[test]
fn without_injection_the_stdlib_is_absent() {
    // The same project, loaded with no stdlib root: its closure is itself
    // alone — the floor modules are simply not present (the E0301 baseline
    // the resolver then reports for any floor ref).
    let mut entries = vec![
        ("/app/project.ck", manifest("app", "")),
        ("/app/Main.ck", "mod Main\n".to_owned()),
    ];
    stdlib_fs(&mut entries);
    let fs: MemFs = entries.into_iter().collect();

    let loaded = load_project(&fs, Path::new("/app"), None);
    assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
    assert_eq!(
        module_names(&loaded),
        ["Main"],
        "no stdlib root → no floor modules in the closure",
    );
}

#[test]
fn stdlib_loads_first_for_stable_file_ids() {
    // Injected first, the stdlib's files take the low FileIds; the project
    // follows. Deterministic ordering matters for span→path rendering.
    let mut entries = vec![
        ("/app/project.ck", manifest("app", "")),
        ("/app/Main.ck", "mod Main\n".to_owned()),
    ];
    stdlib_fs(&mut entries);
    let fs: MemFs = entries.into_iter().collect();

    let loaded = load_project(&fs, Path::new("/app"), Some(Path::new("/std")));
    let module_paths: Vec<&Path> = loaded.module_files().map(|f| f.path.as_path()).collect();
    // The entry's `project.ck` is the module `Project`, read before the
    // unit's modules are discovered, so it sits between the two.
    assert_eq!(
        module_paths,
        [
            Path::new("/std/Alloc.ck"),
            Path::new("/app/project.ck"),
            Path::new("/app/Main.ck")
        ],
        "stdlib module precedes the project's modules in FileId order",
    );
}

#[test]
fn stdlib_overlapping_a_dep_is_loaded_once() {
    // If a project's dependency path happens to *be* the stdlib root, the
    // visited-set collapses the two into one load — no duplicate `Alloc`.
    let mut entries = vec![
        ("/app/project.ck", manifest("app", "\"../std\"")),
        ("/app/Main.ck", "mod Main\n".to_owned()),
    ];
    stdlib_fs(&mut entries);
    let fs: MemFs = entries.into_iter().collect();

    let loaded = load_project(&fs, Path::new("/app"), Some(Path::new("/std")));
    assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
    assert_eq!(
        module_names(&loaded),
        ["Alloc", "Main"],
        "the shared unit loads once despite two routes to it",
    );
}
