//! End-to-end: load a multi-file project through the loader, link it, and
//! resolve a cross-module reference — the on-disk path the `.cktest` harness's
//! page set stands in for.
//!
//! This is the join the loader (L1/L2, `ck_load`) was built for: its parsed,
//! paired files feed `ck_resolve::link_project` unchanged, then N2/N3/N4 run
//! over the linked closure. Here a `.ckh` header exposes `helper`, its `.ck`
//! bodies it, and a second module calls `Lib::helper()` qualified — resolving
//! to that cross-module function handle.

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
            "mod Project\nconst name: String = \"app\"\nconst deps: List<String> = []\n",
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

#[test]
fn cross_module_call_resolves_through_a_loaded_project() {
    let fs = project_fs();
    let loaded = load_project(&fs, Path::new("/app"));
    assert!(
        loaded.diagnostics.is_empty(),
        "load: {:?}",
        loaded.diagnostics
    );

    let mut interner = Interner::new();
    let effects = collect_project_effects(
        loaded.module_files().map(|f| ModuleSource {
            tree: &f.tree,
            src: &f.src,
        }),
        &mut interner,
    );
    assert!(
        effects.diagnostics.is_empty(),
        "effects: {:?}",
        effects.diagnostics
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
    assert!(
        linked.diagnostics.is_empty(),
        "link: {:?}",
        linked.diagnostics
    );

    // Resolve `Main`'s body against the linked closure.
    let main = loaded
        .module_files()
        .find(|f| f.module_name() == Some("Main"))
        .expect("Main module");
    let main_id = linked
        .modules
        .module(interner.intern("Main"))
        .expect("Main id");
    let scope = linked.modules.scope(main_id).expect("Main scope");
    let resolved = resolve_module_bodies(
        &main.tree,
        &main.src,
        scope,
        &linked.modules,
        &effects.table,
        &mut interner,
    );
    assert!(
        resolved.diagnostics.is_empty(),
        "resolve: {:?}",
        resolved.diagnostics
    );

    let resolutions: Vec<Resolution> = resolved.bodies[0].resolutions.values().copied().collect();
    assert!(
        resolutions
            .iter()
            .any(|r| matches!(r, Resolution::Item(ItemRef::Fn(_)))),
        "`Lib::helper` resolves to a cross-module function: {resolutions:?}"
    );
}
