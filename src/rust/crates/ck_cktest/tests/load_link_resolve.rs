//! End-to-end: load a multi-file project through the loader, link it, and
//! resolve a cross-module reference — the on-disk path the `.cktest` harness's
//! page set stands in for.
//!
//! This is the join the loader (L1/L2, `ck_load`) was built for: its parsed,
//! paired files feed `ck_resolve::link_project` unchanged, then N2/N3/N4 run
//! over the linked closure. Here a `.ckh` header exposes `helper`, its `.ck`
//! bodies it, and a second module calls `Lib::helper()` qualified — resolving
//! to that cross-module function handle.
//!
//! It is also where **L6** (stdlib unit injection) is proven end-to-end: a
//! project whose `Main` calls a floor function (`Memory::page_size()`) resolves
//! **clean** when the loader is handed a stdlib root, and is the **E0301** it is
//! today when it is not. The only variable between the two cases is the
//! `stdlib` argument — the same `(fs, root, stdlib) → resolves` pipeline.

use std::path::Path;

use ck_hir::{Interner, ItemRef};
use ck_load::{LoadedKind, MemFs, load_project};
use ck_resolve::{
    FileRole, ModuleFile, ModuleSource, Resolution, collect_project_effects, link_project,
    resolve_module_bodies,
};

/// A one-project `MemFs`: `Lib` exposes `helper` in its header and bodies it;
/// `Main` calls `Lib::helper()` qualified.
fn project_fs() -> MemFs {
    [
        (
            "/app/project.ck",
            "mod Project\nconst name: String = \"app\";\nconst deps: List<String> = [];\n",
        ),
        ("/app/src/Lib.ckh", "mod Lib\nfn helper() -> Int\n"),
        ("/app/src/Lib.ck", "mod Lib\nfn helper() -> Int { 0 }\n"),
        (
            "/app/src/Main.ck",
            "mod Main\nfn run() -> Int { Lib::helper() }\n",
        ),
    ]
    .into_iter()
    .collect()
}

/// A project whose `Main` calls a stdlib floor function, plus a minimal stdlib
/// unit at `/std` exposing it. `Memory` publishes `page_size` in a header (the
/// public-stdlib-API shape) so the call resolves *clean* once the unit is in the
/// closure — the privacy dimension (a private symbol reached cross-module is
/// **E0302**) is N4's, orthogonal to whether the unit was injected. This mirrors
/// the corpus floor refs (`Memory::*`) without the real floor's `intrinsic`
/// bodies, so the *only* variable across the two L6 tests is the `stdlib` arg.
fn project_with_floor_ref() -> MemFs {
    [
        (
            "/app/project.ck",
            "mod Project\nconst name: String = \"app\";\nconst deps: List<String> = [];\n",
        ),
        (
            "/app/src/Main.ck",
            "mod Main\nfn run() -> Int { Memory::page_size() }\n",
        ),
        (
            "/std/project.ck",
            "mod Project\nconst name: String = \"stdlib\";\nconst deps: List<String> = [];\n",
        ),
        ("/std/Memory.ckh", "mod Memory\nfn page_size() -> Int\n"),
        (
            "/std/Memory.ck",
            "mod Memory\nfn page_size() -> Int { 4096 }\n",
        ),
    ]
    .into_iter()
    .collect()
}

/// The whole single-entry front-end: load `/app` from `fs` (optionally injecting
/// `stdlib`), run N2 effects, link the closure, and resolve the body of the
/// module named `entry`. Returns every stage's diagnostic codes (sorted, so a
/// clean run is an empty slice) and that module's resolutions — enough to
/// assert both "resolves clean" and "what each call site bound to".
fn resolve_entry(
    fs: &MemFs,
    stdlib: Option<&Path>,
    entry: &str,
) -> (Vec<&'static str>, Vec<Resolution>) {
    let loaded = load_project(fs, Path::new("/app"), stdlib);
    let mut interner = Interner::new();
    let effects = collect_project_effects(
        loaded.module_files().map(|f| ModuleSource {
            tree: &f.tree,
            src: &f.src,
        }),
        &mut interner,
    );
    let linked = link_project(
        loaded.module_files().map(|f| ModuleFile {
            tree: &f.tree,
            src: &f.src,
            role: match f.kind {
                LoadedKind::Module { is_header: true } => FileRole::Header,
                _ => FileRole::Impl,
            },
        }),
        &mut interner,
    );
    let module = loaded
        .module_files()
        .find(|f| f.module_name() == Some(entry))
        .expect("entry module present");
    let id = linked
        .modules
        .module(interner.intern(entry))
        .expect("entry module id");
    let scope = linked.modules.scope(id).expect("entry module scope");
    let resolved = resolve_module_bodies(
        &module.tree,
        &module.src,
        scope,
        &linked.modules,
        &effects.table,
        &mut interner,
    );

    let mut codes: Vec<&'static str> = loaded
        .diagnostics
        .iter()
        .chain(&effects.diagnostics)
        .chain(&linked.diagnostics)
        .chain(&resolved.diagnostics)
        .map(|d| d.code)
        .collect();
    codes.sort_unstable();
    let resolutions = resolved.bodies[0].resolutions.values().copied().collect();
    (codes, resolutions)
}

#[test]
fn cross_module_call_resolves_through_a_loaded_project() {
    let (codes, resolutions) = resolve_entry(&project_fs(), None, "Main");
    assert!(
        codes.is_empty(),
        "front-end should be clean, got: {codes:?}"
    );
    assert!(
        resolutions
            .iter()
            .any(|r| matches!(r, Resolution::Item(ItemRef::Fn(_)))),
        "`Lib::helper` resolves to a cross-module function: {resolutions:?}",
    );
}

#[test]
fn injected_stdlib_makes_a_floor_ref_resolve_clean() {
    // L6: with the stdlib root handed to the loader, `Memory` joins the closure
    // and `Memory::page_size()` resolves to the stdlib function handle.
    let (codes, resolutions) =
        resolve_entry(&project_with_floor_ref(), Some(Path::new("/std")), "Main");
    assert!(
        codes.is_empty(),
        "with the stdlib injected the floor ref resolves clean, got: {codes:?}",
    );
    assert!(
        resolutions
            .iter()
            .any(|r| matches!(r, Resolution::Item(ItemRef::Fn(_)))),
        "`Memory::page_size` resolves to the injected stdlib function: {resolutions:?}",
    );
}

#[test]
fn without_injection_the_floor_ref_is_e0301() {
    // The same source, no stdlib root: `Memory` is not in the closure, so the
    // qualified head resolves to nothing — the E0301 the corpus declares today.
    let (codes, _) = resolve_entry(&project_with_floor_ref(), None, "Main");
    assert_eq!(
        codes,
        ["E0301"],
        "without injection the floor ref is an undeclared name",
    );
}
