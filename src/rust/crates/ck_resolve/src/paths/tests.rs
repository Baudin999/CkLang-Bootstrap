//! Unit tests for `super::resolve_qualified` / `super::resolve_constructor_path` —
//! split out of `paths.rs` for the R3 file-LoC cap.

use crate::bodies::{Resolution, ResolvedBody, ResolvedModule};
use crate::{FileRole, ModuleFile, link_project, resolve_module_bodies};
use ck_hir::{Interner, ItemRef};
use ck_lex::lex;
use ck_parser::parse;
use ck_span::FileId;
use ck_syntax::SyntaxNode;

/// Link a multi-file project (effect table + module table over the whole
/// set) and resolve the **last** file's bodies — the "caller" whose
/// qualified paths reach the earlier files. This is the cross-module N4
/// pipeline the harness runs, minimised to the files one test needs.
fn resolve_project(files: &[(FileRole, &str)]) -> (ResolvedModule, Interner) {
    let trees: Vec<SyntaxNode> = files
        .iter()
        .enumerate()
        .map(|(i, (_, src))| {
            let file = FileId(u32::try_from(i).expect("test file index"));
            parse(file, lex(file, src)).tree
        })
        .collect();
    let mut interner = Interner::new();
    let effects = crate::collect_project_effects(
        trees
            .iter()
            .enumerate()
            .map(|(i, tree)| crate::ModuleSource {
                tree,
                src: files[i].1,
            }),
        &mut interner,
    );
    assert!(
        effects.diagnostics.is_empty(),
        "effects: {:?}",
        effects.diagnostics
    );
    let linked = link_project(
        trees.iter().enumerate().map(|(i, tree)| ModuleFile {
            tree,
            src: files[i].1,
            role: files[i].0,
        }),
        &mut interner,
    );
    assert!(
        linked.diagnostics.is_empty(),
        "link: {:?}",
        linked.diagnostics
    );
    let last = trees.len() - 1;
    let (caller_tree, caller_src) = (&trees[last], files[last].1);
    let (caller_name, _) = crate::module_name(caller_tree, caller_src, &mut interner);
    let caller = linked.modules.module(caller_name).expect("caller module");
    let scope = linked.modules.scope(caller).expect("caller scope");
    let resolved = resolve_module_bodies(
        caller_tree,
        caller_src,
        scope,
        &linked.modules,
        &effects.table,
        &mut interner,
    );
    (resolved, interner)
}

/// Every reference resolution in `body`, paired with its source text.
fn refs<'a>(body: &ResolvedBody, src: &'a str) -> Vec<(&'a str, Resolution)> {
    body.resolutions
        .iter()
        .map(|(span, res)| (&src[span.start.to_usize()..span.end.to_usize()], *res))
        .collect()
}

#[test]
fn qualified_path_to_unknown_module_fires_e0301() {
    // `Mod::g` — no module or effect named `Mod` is linked, so N4 reports
    // the head unresolved (the qualified-path half of E0301).
    let (out, _) = resolve_project(&[(FileRole::Impl, "mod M\nfn f() -> Int { Mod::g(1) }\n")]);
    assert_eq!(out.diagnostics.len(), 1);
    assert_eq!(out.diagnostics[0].code, "E0301");
    let rs = refs(&out.bodies[0], "mod M\nfn f() -> Int { Mod::g(1) }\n");
    assert_eq!(rs, vec![("Mod", Resolution::Unresolved)]);
}

#[test]
fn same_module_data_variant_resolves_to_variant_handle() {
    // `Color::Red` — `Color` is a same-module data type. Variant
    // collection (this slice) records `Red` under its own TypeId; N4
    // returns `Resolution::Variant(red_id)` at the head span.
    let src = "mod M\n\ndata Color { Red, Green }\n\nfn f() -> Color { Color::Red }\n";
    let (out, _) = resolve_project(&[(FileRole::Impl, src)]);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let rs = refs(&out.bodies[0], src);
    assert_eq!(rs.len(), 1, "one variant ref recorded: {rs:?}");
    assert_eq!(rs[0].0, "Color");
    assert!(
        matches!(rs[0].1, Resolution::Variant(_)),
        "variant access resolves to Resolution::Variant: {:?}",
        rs[0].1,
    );
}

#[test]
fn unknown_variant_on_same_module_data_type_fires_e0301() {
    // `Color::Purple` — `Color` is a data type but `Purple` is not one
    // of its variants. The narrower diagnostic ("`Purple` not in data
    // type `Color`") wins over the generic unresolved-head form because
    // we already know the head is a data type.
    let src = "mod M\n\ndata Color { Red, Green }\n\nfn f() -> Color { Color::Purple }\n";
    let (out, _) = resolve_project(&[(FileRole::Impl, src)]);
    assert_eq!(out.diagnostics.len(), 1, "{:?}", out.diagnostics);
    assert_eq!(out.diagnostics[0].code, "E0301");
    assert!(
        out.diagnostics[0].message.contains("`Purple`")
            && out.diagnostics[0].message.contains("`Color`"),
        "diagnostic names both the missing variant and the parent: {}",
        out.diagnostics[0].message,
    );
}

#[test]
fn cross_module_public_fn_resolves_to_its_handle() {
    // `Geometry` exposes `double` in its header; `App` calls it qualified.
    let header = (
        FileRole::Header,
        "mod Geometry\n\nfn double(n: Int) -> Int { n + n }\n",
    );
    let app = (
        FileRole::Impl,
        "mod App\n\nfn run() -> Int { Geometry::double(21) }\n",
    );
    let (out, _) = resolve_project(&[header, app]);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let rs = refs(&out.bodies[0], app.1);
    assert_eq!(rs.len(), 1);
    assert_eq!(rs[0].0, "Geometry");
    assert!(matches!(rs[0].1, Resolution::Item(ItemRef::Fn(_))));
}

#[test]
fn private_cross_module_access_fires_e0302() {
    // `Helpers` is a lone `.ck` (no header) → `secret` is module-private;
    // `App` reaching `Helpers::secret` is denied.
    let helpers = (FileRole::Impl, "mod Helpers\n\nfn secret() -> Int { 0 }\n");
    let app = (
        FileRole::Impl,
        "mod App\n\nfn run() -> Int { Helpers::secret() }\n",
    );
    let (out, _) = resolve_project(&[helpers, app]);
    assert_eq!(out.diagnostics.len(), 1);
    assert_eq!(out.diagnostics[0].code, "E0302");
    assert!(
        out.diagnostics[0]
            .message
            .contains("private to module `Helpers`"),
        "self-contained message names the owning module: {}",
        out.diagnostics[0].message
    );
}

#[test]
fn wrong_kind_type_in_value_position_fires_e0303() {
    // `Shapes::Point` is a public type; using it as a value is wrong-kind.
    let header = (
        FileRole::Header,
        "mod Shapes\n\nrecord Point { x: Int, y: Int }\n",
    );
    let app = (
        FileRole::Impl,
        "mod App\n\nfn run() -> Int { let p = Shapes::Point; 0 }\n",
    );
    let (out, _) = resolve_project(&[header, app]);
    assert_eq!(out.diagnostics.len(), 1);
    assert_eq!(out.diagnostics[0].code, "E0303");
}

#[test]
fn effect_operation_resolves_to_its_op_handle() {
    // `Log::info` — `Log` is a project effect, `info` one of its ops.
    let logging = (
        FileRole::Impl,
        "mod Logging\n\neffect Log {\n  fn info(msg: String) -> Unit\n  test {\n    fn info(msg: String) -> Unit {}\n  }\n}\n",
    );
    let app = (
        FileRole::Impl,
        "mod App\n\nfn run() -> Unit { Log::info(\"hi\") }\n",
    );
    let (out, _) = resolve_project(&[logging, app]);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let rs = refs(&out.bodies[0], app.1);
    assert_eq!(rs.len(), 1);
    assert_eq!(rs[0].0, "Log");
    assert!(matches!(rs[0].1, Resolution::Op(_)));
}

#[test]
fn unknown_operation_on_known_effect_fires_e0301() {
    let logging = (
        FileRole::Impl,
        "mod Logging\n\neffect Log {\n  fn info(msg: String) -> Unit\n  test {\n    fn info(msg: String) -> Unit {}\n  }\n}\n",
    );
    let app = (
        FileRole::Impl,
        "mod App\n\nfn run() -> Unit { Log::nope(\"hi\") }\n",
    );
    let (out, _) = resolve_project(&[logging, app]);
    assert_eq!(out.diagnostics.len(), 1);
    assert_eq!(out.diagnostics[0].code, "E0301");
}

#[test]
fn effect_op_resolves_through_a_same_named_capability_module() {
    // The stdlib capability pattern: `mod Log` *wraps* `effect Log`, so the
    // head `Log` classifies as a module. `Log::info` must still reach the
    // effect operation — `narrow_in_module` falls back to the same-named
    // effect when the segment names no module item. (Regression guard for
    // the corpus `Log::info` / `Panic::raise` gap the closure exposed.)
    let logging = (
        FileRole::Impl,
        "mod Log\n\neffect Log {\n  fn info(msg: String) -> Unit\n  test {\n    fn info(msg: String) -> Unit {}\n  }\n}\n",
    );
    let app = (
        FileRole::Impl,
        "mod App\n\nfn run() -> Unit { Log::info(\"hi\") }\n",
    );
    let (out, _) = resolve_project(&[logging, app]);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let rs = refs(&out.bodies[0], app.1);
    assert_eq!(rs.len(), 1);
    assert_eq!(rs[0].0, "Log");
    assert!(
        matches!(rs[0].1, Resolution::Op(_)),
        "`Log::info` resolves to the wrapped effect's op: {:?}",
        rs[0].1,
    );
}

#[test]
fn qualified_type_in_constructor_position_resolves_to_the_type() {
    // `Shapes::Point { … }` — a record literal whose head is a *qualified*
    // type path. In value position a type is wrong-kind (E0303, the
    // `wrong_kind_type_in_value_position` test), but a constructor head
    // legitimately names a type, so it resolves to the type rather than
    // erroring. (Regression guard for the corpus `Error::OutOfMemory {}`.)
    let header = (
        FileRole::Header,
        "mod Shapes\n\nrecord Point { x: Int, y: Int }\n",
    );
    let app = (
        FileRole::Impl,
        "mod App\n\nfn run() -> Int { Shapes::Point { x: 1, y: 2 }; 0 }\n",
    );
    let (out, _) = resolve_project(&[header, app]);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let rs = refs(&out.bodies[0], app.1);
    assert!(
        rs.iter()
            .any(|(t, r)| *t == "Shapes" && matches!(r, Resolution::Item(ItemRef::Type(_)))),
        "constructor head resolves to the cross-module type: {rs:?}",
    );
}

#[test]
fn same_module_record_sharing_the_module_name_does_not_block_a_constructor_head() {
    // The §2a actor-page shape: a page declares `record Sink` (the actor's
    // own desugared state record) alongside `mod Sink`, so `Sink::Report {
    // }` — a self-qualified constructor head, e.g. a self-send's payload —
    // has a head (`Sink`) that names BOTH the enclosing module and a
    // same-module record. `classify_head` picks `SameModuleType` (records
    // take precedence over the module table), and `resolve_qualified`
    // already had the record/module fallback for this exact collision
    // (`record_head_module_fallback`) — but `resolve_constructor_path` only
    // checked for `HeadKind::Module` directly and fell straight to the
    // VALUE-position path otherwise, so a legitimate constructor head
    // mis-fired E0303 ("expected a value, but `Report` is a type"). T7,
    // 2026-08-11 — regression guard.
    let app = (
        FileRole::Impl,
        "mod Sink\n\nrecord Sink { id: Int }\nrecord Report {}\n\nfn make() -> Report { \
         Sink::Report {} }\n",
    );
    let (out, _) = resolve_project(&[app]);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let rs = refs(&out.bodies[0], app.1);
    assert!(
        rs.iter()
            .any(|(t, r)| *t == "Sink" && matches!(r, Resolution::Item(ItemRef::Type(_)))),
        "constructor head resolves to the same-module type: {rs:?}",
    );
}

#[test]
fn qualified_constructor_head_on_a_type_in_value_position_still_fires_e0303() {
    // The constructor relaxation is scoped to *record-literal heads*: a
    // qualified type used as a bare value (no `{ … }`) is still wrong-kind
    // (E0303). This guards that `resolve_constructor_path` did not loosen
    // the value-position rule `resolve_qualified` enforces.
    let header = (
        FileRole::Header,
        "mod Shapes\n\nrecord Point { x: Int, y: Int }\n",
    );
    let app = (
        FileRole::Impl,
        "mod App\n\nfn run() -> Int { let p = Shapes::Point; 0 }\n",
    );
    let (out, _) = resolve_project(&[header, app]);
    assert_eq!(out.diagnostics.len(), 1, "{:?}", out.diagnostics);
    assert_eq!(out.diagnostics[0].code, "E0303");
}
