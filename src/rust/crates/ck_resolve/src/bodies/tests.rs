//! Tests for [`crate::bodies`] — body resolution (N3/N4) over the real
//! parse → link → resolve pipeline. Split out of `bodies.rs` to keep that
//! file under architectural rule R3's line-count cap; the test `mod` is
//! declared `#[cfg(test)] mod tests;` in the parent.

use super::*;
use crate::{FileRole, ModuleFile, link_project};
use ck_hir::ItemRef;
use ck_lex::lex;
use ck_parser::parse;
use ck_span::FileId;

/// Parse, link the single page as one impl-only module, then resolve its
/// bodies — the real N1→L3/L4→N3/N4 pipeline a single-page build runs.
/// The project effect table is empty here; effect-op resolution is covered
/// by the qualified-path tests that build one.
fn resolve(src: &str) -> (ResolvedModule, Interner) {
    let file = FileId(0);
    let parsed = parse(file, lex(file, src));
    let mut interner = Interner::new();
    let linked = link_project(
        [ModuleFile {
            tree: &parsed.tree,
            src,
            role: FileRole::Impl,
        }],
        &mut interner,
    );
    assert!(
        linked.diagnostics.is_empty(),
        "link erred: {:?}",
        linked.diagnostics
    );
    let (_, scope) = linked.modules.iter().next().expect("one linked module");
    let effects = ProjectEffectTable::default();
    let resolved = resolve_module_bodies(
        &parsed.tree,
        src,
        scope,
        &linked.modules,
        &effects,
        &mut interner,
    );
    (resolved, interner)
}

/// Every reference resolution in `body`, paired with its source text, in
/// source order (the `BTreeMap` is span-keyed).
fn refs<'a>(body: &ResolvedBody, src: &'a str) -> Vec<(&'a str, Resolution)> {
    body.resolutions
        .iter()
        .map(|(span, res)| (&src[span.start.to_usize()..span.end.to_usize()], *res))
        .collect()
}

fn local_name<'a>(body: &ResolvedBody, interner: &'a Interner, id: LocalId) -> &'a str {
    interner.resolve(body.locals[id.0 as usize].name)
}

#[test]
fn parameter_and_let_references_resolve_to_their_binders() {
    let src = "mod M\nfn f(a: Int) -> Int { let b = a; b }\n";
    let (out, interner) = resolve(src);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let body = &out.bodies[0];
    let rs = refs(body, src);
    // `a` (in `let b = a`) → the parameter; `b` (trailing) → the `let`.
    assert_eq!(rs.len(), 2);
    let Resolution::Local(a) = rs[0].1 else {
        panic!("`a` should be a local: {:?}", rs[0]);
    };
    assert_eq!((rs[0].0, local_name(body, &interner, a)), ("a", "a"));
    let Resolution::Local(b) = rs[1].1 else {
        panic!("`b` should be a local: {:?}", rs[1]);
    };
    assert_eq!((rs[1].0, local_name(body, &interner, b)), ("b", "b"));
}

#[test]
fn inner_scope_shadow_resolves_closest_and_is_silent() {
    // The inner block re-binds `p`; the trailing `p` must resolve to the
    // inner binder, with NO diagnostic (shadowing is silent at the compiler).
    let src = "mod M\nfn f() -> Int { let p = 1; { let p = 2; p } }\n";
    let (out, _) = resolve(src);
    assert!(
        out.diagnostics.is_empty(),
        "nested shadow must be silent: {:?}",
        out.diagnostics
    );
    let body = &out.bodies[0];
    // Two `p` binders allocated outer-first; trailing `p` resolves to the
    // inner one (LocalId 1), not the outer (LocalId 0).
    let rs = refs(body, src);
    assert_eq!(rs, vec![("p", Resolution::Local(LocalId(1)))]);
}

#[test]
fn same_scope_duplicate_let_fires_e0305_naming_both() {
    let src = "mod M\nfn f() -> Int { let x = 1; let x = 2; x }\n";
    let (out, _) = resolve(src);
    assert_eq!(out.diagnostics.len(), 1);
    let diag = &out.diagnostics[0];
    assert_eq!(diag.code, "E0305");
    assert_eq!(diag.labels.len(), 1, "names the first binding");
    assert!(
        diag.labels[0].span.start < diag.span.start,
        "label points at the earlier binder"
    );
    // The reference still resolves — to the first (kept) binding.
    let rs = refs(&out.bodies[0], src);
    assert_eq!(rs, vec![("x", Resolution::Local(LocalId(0)))]);
}

#[test]
fn duplicate_parameter_fires_e0305() {
    let src = "mod M\nfn f(x: Int, x: Int) -> Int { x }\n";
    let (out, _) = resolve(src);
    assert_eq!(out.diagnostics.len(), 1);
    assert_eq!(out.diagnostics[0].code, "E0305");
}

#[test]
fn unknown_reference_fires_e0301() {
    let src = "mod M\nfn f() -> Int { nope }\n";
    let (out, _) = resolve(src);
    assert_eq!(out.diagnostics.len(), 1);
    assert_eq!(out.diagnostics[0].code, "E0301");
    let rs = refs(&out.bodies[0], src);
    assert_eq!(rs, vec![("nope", Resolution::Unresolved)]);
}

#[test]
fn reference_to_module_level_declaration_resolves_to_item() {
    // `g` is not a local; it resolves through the module symbol table.
    let src = "mod M\nfn f() -> Int { g() }\n\nfn g() -> Int { 1 }\n";
    let (out, _) = resolve(src);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let rs = refs(&out.bodies[0], src);
    assert_eq!(rs.len(), 1);
    assert_eq!(rs[0].0, "g");
    assert!(matches!(rs[0].1, Resolution::Item(ItemRef::Fn(_))));
}

#[test]
fn let_rhs_resolves_in_scope_before_the_new_binder() {
    // `let x = x;` — the RHS `x` reads the parameter (outer), then the
    // body binder shadows it; the trailing `x` reads the body binder.
    let src = "mod M\nfn f(x: Int) -> Int { let x = x; x }\n";
    let (out, _) = resolve(src);
    assert!(
        out.diagnostics.is_empty(),
        "param→body is a shadow, not a same-scope dup: {:?}",
        out.diagnostics
    );
    let rs = refs(&out.bodies[0], src);
    // RHS `x` (earlier span) → parameter (LocalId 0); trailing `x` → the
    // body `let` (LocalId 1).
    assert_eq!(
        rs,
        vec![
            ("x", Resolution::Local(LocalId(0))),
            ("x", Resolution::Local(LocalId(1))),
        ]
    );
}

#[test]
fn lambda_for_and_match_binders_resolve() {
    // Lambda parameter, `for` binder, and `match`-arm binder each resolve
    // inside their own scope.
    // Lambda params carry a mandatory type annotation (parser slice #40);
    // the annotation is a type position, so it adds no value-reference.
    let lambda = "mod M\nfn f() -> Int { let g = (y: Int) => y; g(0) }\n";
    let (out, interner) = resolve(lambda);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let rs = refs(&out.bodies[0], lambda);
    // `y` (lambda body) → the lambda param; `g` (call) → the `let`.
    let Resolution::Local(y) = rs[0].1 else {
        panic!("lambda body `y` should be a local: {:?}", rs[0]);
    };
    assert_eq!(
        (rs[0].0, local_name(&out.bodies[0], &interner, y)),
        ("y", "y")
    );

    let matched = "mod M\nfn f(xs: List<Int>) -> Int { match xs { [a] -> a, _ -> 0 } }\n";
    let (out, interner) = resolve(matched);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let rs = refs(&out.bodies[0], matched);
    // scrutinee `xs` → parameter; arm body `a` → the list-pattern binder.
    assert_eq!(rs[0].0, "xs");
    assert!(matches!(rs[0].1, Resolution::Local(_)));
    let Resolution::Local(a) = rs[1].1 else {
        panic!("arm body `a` should be a local: {:?}", rs[1]);
    };
    assert_eq!(
        (rs[1].0, local_name(&out.bodies[0], &interner, a)),
        ("a", "a")
    );
}

#[test]
fn const_initializer_is_a_resolved_body() {
    let src = "mod M\nconst K: Int = base;\n";
    let (out, _) = resolve(src);
    // `base` is undefined → E0301 inside the const initializer body.
    assert_eq!(out.bodies.len(), 1);
    assert_eq!(out.diagnostics.len(), 1);
    assert_eq!(out.diagnostics[0].code, "E0301");
}

#[test]
fn no_module_outside_the_floor_may_write_a_bare_intrinsic_body() {
    // THE ALLOW-LIST IS EMPTY (slice 3d, 2026-08-14). `Test::arm` was the last
    // shape this test asserted CLEAN — one of the four ambient test-cell forms
    // that were the whole condemned-compound allow-list — and it is deleted,
    // re-expressed as an ordinary actor's state (`AssertActor.ck`). So the
    // answer for every module but `Floor` is now E0309, with no exemption to
    // be on: the old Supervisor/Scheduler rows died with the routing slice,
    // these four with this one, and the ratchet has reached zero
    // (`ck_driver::tests::architecture::floor::f2_no_condemned_compound_survives`).
    let (out, _) = resolve("mod Test\nfn arm() -> Int = intrinsic\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0309"), "codes={codes:?}");
}

#[test]
fn unregistered_intrinsic_body_emits_e0309() {
    // `Memory::frobnicate` is not a registered floor op → E0309. The qualified
    // name (`Module::op`) is the registry key; the floor target is never named
    // in source.
    let (out, _) = resolve("mod Memory\nfn frobnicate() -> Int = intrinsic\n");
    let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0309"), "codes={codes:?}");
}
