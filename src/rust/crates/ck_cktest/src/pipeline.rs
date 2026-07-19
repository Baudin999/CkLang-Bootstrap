//! The v0 compiler pipeline, run page-by-page over a parsed `.cktest` fixture.
//!
//! [`render`](crate::render) owns the structural diagnostic collection and the
//! two output surfaces; this module is the cascade it drives — lex/parse, then
//! the name-resolution passes (N2–N4 / L3–L4), then the type-check passes
//! (TY2 / TY4a–c). Each pass appends to the shared `diags` vec in the
//! byte-stable order the goldens assert. Pulled out of `lib.rs` for the R3
//! file-LoC cap; the cascade reads top-down.

use ck_diag::Diagnostic;
use ck_hir::{Interner, ItemRef, ModuleScope, Symbol};
use ck_lex::{SyntaxKind, lex, render_tokens};
use ck_parser::parse as parse_source;
use ck_resolve::{
    FileRole, ModuleFile, ModuleSource, ResolvedModule, collect_project_effects, link_project,
    lower_body, resolve_module_bodies,
};
use ck_span::FileId;
use ck_syntax::{DeclHead, FnDecl, SyntaxNode, child_nodes, render_cst};
use ck_types::{
    ConstEvalBodies, ParsedModule, build_coherence_table, build_field_types, build_payload_types,
    build_receive_sets, build_spawn_sigs, build_trait_methods, check_field_rules,
    check_impl_conformance, lift_signatures, type_check_module,
};

use crate::CkTest;

/// Build the project-global const-eval body provider — every reachable fn's
/// lowered HIR body (interpreted on demand when folding a size-generic impl
/// head's result arithmetic) plus every floor-intrinsic fn's opcode (the leaf
/// the fold bottoms at). Gathered across ALL pages so a cross-page impl / floor
/// body (the `Add` impl's `Floor::iadd`) is reachable during checking. Shared by
/// both check harnesses.
#[must_use]
pub fn build_const_eval_bodies<'a>(
    pages: impl IntoIterator<Item = (&'a SyntaxNode, &'a str, &'a ModuleScope, &'a ResolvedModule)>,
    interner: &mut Interner,
) -> ConstEvalBodies {
    let mut provider = ConstEvalBodies::new();
    for (tree, src, scope, resolved) in pages {
        for node in child_nodes(tree) {
            match DeclHead::from_node(node) {
                Some(DeclHead::Fn(f)) => {
                    if let Some(name) = f.name() {
                        let sym = interner.intern(name.text(src));
                        if let Some(ItemRef::Fn(fn_id)) = scope.lookup(sym).map(|e| e.item) {
                            register_fold_fn(&mut provider, f, fn_id, src, resolved, interner);
                        }
                    }
                }
                Some(DeclHead::Impl(impl_decl)) => {
                    for method in impl_decl.methods() {
                        if let Some(name) = method.name()
                            && let Some(fn_id) = interner.impl_method_fn(name.span)
                        {
                            register_fold_fn(&mut provider, method, fn_id, src, resolved, interner);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    provider
}

/// Register one fn into the const-eval provider: a floor `= intrinsic.<opcode>`
/// leaf records its opcode (the fold's bottom); any other fn records its lowered
/// HIR body (interpreted on demand). A body the resolver never bound is skipped.
fn register_fold_fn(
    provider: &mut ConstEvalBodies,
    f: FnDecl<'_>,
    fn_id: ck_hir::FnId,
    src: &str,
    resolved: &ResolvedModule,
    interner: &mut Interner,
) {
    if let Some(op_span) = f.intrinsic_opcode_span() {
        provider.insert_opcode(
            fn_id,
            src[op_span.start.to_usize()..op_span.end.to_usize()].to_owned(),
        );
        return;
    }
    let (Some(body_node), Some(&idx)) = (f.body(), resolved.bodies_by_fn.get(&fn_id)) else {
        return;
    };
    let Some(resolved_body) = resolved.bodies.get(idx) else {
        return;
    };
    provider.insert_body(fn_id, lower_body(body_node, resolved_body, src, interner));
}

/// Build the const-eval body provider for a fixture over every resolved page,
/// pairing each page's tree / source / scope with its resolved bodies. The
/// cktest form of the driver's `build_closure_const_eval`.
fn closure_const_eval(
    test: &CkTest,
    parsed: &[(usize, SyntaxNode)],
    linked: &ck_resolve::LinkedProject,
    resolved_per_page: &[(usize, ResolvedModule, ck_hir::ModuleId)],
    interner: &mut Interner,
) -> ConstEvalBodies {
    build_const_eval_bodies(
        resolved_per_page
            .iter()
            .filter_map(|(idx, resolved, module)| {
                let scope = linked.modules.scope(*module)?;
                let tree = &parsed.iter().find(|(i, _)| i == idx)?.1;
                Some((tree, test.pages[*idx].source.as_str(), scope, resolved))
            }),
        interner,
    )
}

/// The content-driven glyph → resolved-method binding for the standard operator
/// table (`+` → `add`, `++` → `concat`, …), interned against `interner`.
/// Threaded into [`build_coherence_table`] so a type-level value expression
/// (`String<sa + sb>`) records the resolved method, never an operator glyph —
/// keeping every operator name out of `ck_types`. Shared by both check
/// harnesses (the cktest pipeline and the driver typechecker).
#[must_use]
pub fn standard_glyph_methods(interner: &mut Interner) -> Vec<(SyntaxKind, Symbol)> {
    ck_parser::standard_operator_table()
        .infix_methods()
        .into_iter()
        .map(|(glyph, method)| (glyph, interner.intern(method)))
        .collect()
}

/// The live stdlib floor the fixtures type against, embedded from the same
/// files the corpus loader injects (`tests/corpus/stdlib/`) so the two
/// harnesses cannot drift: the leaf declarations + machine types (Floor.ckh),
/// their bodies (Floor.ck), and the scalar aliases (Types.ck).
const AMBIENT_FLOOR: &[(&str, &str)] = &[
    (
        "/std/Floor.ckh",
        include_str!("../../../../../tests/corpus/stdlib/Floor.ckh"),
    ),
    (
        "/std/Floor.ck",
        include_str!("../../../../../tests/corpus/stdlib/Floor.ck"),
    ),
    (
        "/std/Types.ck",
        include_str!("../../../../../tests/corpus/stdlib/Types.ck"),
    ),
];

/// Parse the ambient floor units (see [`AMBIENT_FLOOR`]), assigning `FileId`s
/// after the fixture pages (`offset`..). A parse diagnostic here is a broken
/// stdlib — it fails loudly, never leaks into a fixture's golden output.
fn parse_ambient_floor(offset: usize) -> Vec<(SyntaxNode, &'static str, FileRole)> {
    AMBIENT_FLOOR
        .iter()
        .enumerate()
        .map(|(k, (path, src))| {
            #[allow(clippy::cast_possible_truncation)]
            // Reason: three ambient files after a fixture's small page count.
            let file = FileId((offset + k) as u32);
            let out = parse_source(file, lex(file, src));
            assert!(
                out.diagnostics.is_empty(),
                "the ambient stdlib floor must parse clean ({path}): {:?}",
                out.diagnostics
            );
            (out.tree, *src, role_of(path))
        })
        .collect()
}

/// Pass 1: lex and parse every page, appending the `tokens` and `cst` sections
/// and the parse diagnostics (in page order), and returning each page's parse
/// tree paired with its page index — the resolution passes need the whole
/// module set in hand.
pub(crate) fn lex_parse_pages(
    test: &CkTest,
    tokens: &mut String,
    cst: &mut String,
    diags: &mut Vec<Diagnostic>,
) -> Vec<(usize, SyntaxNode)> {
    let mut parsed = Vec::with_capacity(test.pages.len());
    for (idx, page) in test.pages.iter().enumerate() {
        // A single fixture has well under `u32::MAX` pages; the cast is
        // structurally safe.
        #[allow(clippy::cast_possible_truncation)]
        // Reason: page count is bounded by file size, far below u32::MAX.
        let file = FileId(idx as u32);
        let lex_out = lex(file, &page.source);

        if !tokens.is_empty() {
            tokens.push('\n');
        }
        tokens.push_str(&page.path);
        tokens.push_str(":\n");
        tokens.push_str(&render_tokens(&lex_out, &page.source));

        let parse_out = parse_source(file, lex_out);

        if !cst.is_empty() {
            cst.push('\n');
        }
        cst.push_str(&page.path);
        cst.push_str(":\n");
        cst.push_str(&render_cst(&parse_out.tree, &page.source));

        diags.extend(parse_out.diagnostics);
        parsed.push((idx, parse_out.tree));
    }
    parsed
}

/// Passes 2–5: name resolution over the parsed module set, all sharing the one
/// project-global `interner`. The effect-uniqueness pass (E0501) runs first —
/// front-loaded so a duplicate effect surfaces before any per-module cascade
/// (`docs/impl/resolution/N2-effect-uniqueness.md`). The linker then pairs each
/// module's header/impl pages and assembles the project module table (E0304 /
/// E0602, slices L3–L4). Finally each page's bodies resolve against its
/// module's merged scope, with the project tables in hand for qualified paths
/// (E0301 / E0302 / E0303 / E0305, slices N3–N4).
pub(crate) fn resolve_pages(
    test: &CkTest,
    parsed: &[(usize, SyntaxNode)],
    interner: &mut Interner,
    diags: &mut Vec<Diagnostic>,
) {
    let effects = collect_project_effects(
        parsed.iter().map(|(idx, tree)| ModuleSource {
            tree,
            src: &test.pages[*idx].source,
        }),
        interner,
    );
    diags.extend_from_slice(&effects.diagnostics);

    // The ambient floor (slice_primitives): every scalar is a DECLARED
    // `Floor.ck` leaf and `Int`/`Float`/`Size` are `Types.ck` aliases, so the
    // fixtures type against the live stdlib declarations exactly as a real
    // compile does. The units are parsed and their DECLARATIONS collected
    // (appended after the fixture pages, so fixture indices are stable);
    // their bodies are not resolved or checked here — the corpus/driver
    // suites own that. A diagnostic from the ambient floor is a broken
    // stdlib, never fixture behavior — it fails loudly below.
    let ambient = parse_ambient_floor(parsed.len());

    // L3 + L4: pair `.ckh`/`.ck` pages by module name and table every module.
    let linked = link_project(
        parsed
            .iter()
            .map(|(idx, tree)| ModuleFile {
                tree,
                src: &test.pages[*idx].source,
                role: role_of(&test.pages[*idx].path),
            })
            .chain(ambient.iter().map(|(tree, src, role)| ModuleFile {
                tree,
                src,
                role: *role,
            })),
        interner,
    );
    let fixture_files = u32::try_from(parsed.len()).unwrap_or(u32::MAX);
    let (fixture_diags, ambient_diags): (Vec<_>, Vec<_>) = linked
        .diagnostics
        .iter()
        .cloned()
        .partition(|d| d.span.file.0 < fixture_files);
    assert!(
        ambient_diags.is_empty(),
        "the ambient stdlib floor must collect clean: {ambient_diags:?}"
    );
    diags.extend_from_slice(&fixture_diags);

    // N3 + N4: resolve each page's bodies against its module's merged scope.
    // Stash the resolved modules so the TY2 type-check pass below can walk
    // them alongside the parsed trees without re-running resolution.
    let mut resolved_per_page: Vec<(usize, ResolvedModule, ck_hir::ModuleId)> =
        Vec::with_capacity(parsed.len());
    for ((idx, tree), &module) in parsed.iter().zip(&linked.file_modules) {
        let Some(scope) = linked.modules.scope(module) else {
            continue;
        };
        let resolved = resolve_module_bodies(
            tree,
            &test.pages[*idx].source,
            scope,
            &linked.modules,
            &effects.table,
            interner,
        );
        diags.extend_from_slice(&resolved.diagnostics);
        resolved_per_page.push((*idx, resolved, module));
    }

    typecheck_pages(test, parsed, &linked, &resolved_per_page, interner, diags);
}

/// TY2: bidirectional core. First the project-wide signature lift (so forward
/// references inside one module resolve to a known `Fn`-shape type), then
/// per-page body walks producing the E07xx diagnostics. Pulled out of
/// [`resolve_pages`] for the R4 line-count cap; the cascade reads top-down.
fn typecheck_pages(
    test: &CkTest,
    parsed: &[(usize, SyntaxNode)],
    linked: &ck_resolve::LinkedProject,
    resolved_per_page: &[(usize, ResolvedModule, ck_hir::ModuleId)],
    interner: &mut Interner,
    diags: &mut Vec<Diagnostic>,
) {
    let pages = || {
        parsed.iter().map(|(idx, tree)| ParsedModule {
            tree,
            src: &test.pages[*idx].source,
            module: linked.file_modules[*idx],
        })
    };
    let signatures = lift_signature_cache(test, parsed, linked, interner);
    // TY5 builds the project-global trait-method table (front-loaded like the
    // signature lift); the per-body walk reads it to resolve `r.f(…)` sugar. The
    // lift also emits E0730 for a mis-placed (non-final) primary-`T` receiver
    // parameter (the data-last trailing-`T` rule). Built **before** the coherence
    // table, which reads each trait's input positions (`plan_traits §1a`) to key
    // an impl by its operand arity.
    let (trait_methods, trait_method_diags) =
        build_trait_methods(pages(), &linked.modules, interner);
    // TY4a builds the project-global coherence table; E0709 fires here on a
    // duplicate impl. TY4b consults it at each generic call to decide predicates.
    let glyph_methods = standard_glyph_methods(interner);
    let (coherence, coherence_diags) = build_coherence_table(
        pages(),
        &linked.modules,
        &trait_methods,
        interner,
        &glyph_methods,
    );
    diags.extend_from_slice(&coherence_diags);
    diags.extend_from_slice(&trait_method_diags);
    // T-1b conformance (debt #36): every impl method's signature vs its trait's
    // declaration (**E0751**); empty map — no `.cktest` `LiteralClaims` synthesis.
    diags.extend(check_impl_conformance(
        pages(),
        &linked.modules,
        &signatures,
        &trait_methods,
        interner,
        &glyph_methods,
        &std::collections::HashMap::new(),
    ));
    let field_types = build_field_checks(test, parsed, linked, &coherence, interner, diags);
    let payload_types = build_payload_cache(test, parsed, linked, interner);
    let receive_sets = build_receive_cache(test, parsed, linked, interner);
    let spawn_sigs = build_spawn_cache(test, parsed, linked, interner);
    // The const-eval body provider, over every page (see `closure_const_eval`).
    let const_eval = closure_const_eval(test, parsed, linked, resolved_per_page, interner);
    for (idx, resolved, module) in resolved_per_page {
        let Some(scope) = linked.modules.scope(*module) else {
            continue;
        };
        let tree = &parsed
            .iter()
            .find(|(i, _)| i == idx)
            .expect("tree for resolved page")
            .1;
        let typecheck = type_check_module(
            tree,
            &test.pages[*idx].source,
            scope,
            resolved,
            &signatures,
            &coherence,
            &trait_methods,
            &const_eval,
            &field_types,
            &payload_types,
            &receive_sets,
            &spawn_sigs,
            interner,
        );
        diags.extend_from_slice(&typecheck.diagnostics);
    }
}

/// `TY4c`: build the project-global field-type cache (lazy field types N1
/// deferred), then run the record/trait field-rule checks — **E0711** (a
/// derived `Equals`/`Hash` whose field types are not themselves derivable) and
/// **E0727** (a record field colliding with a composed trait's contributed
/// field). Returns the cache the per-body walk reads to type `record.field`;
/// the rule diagnostics are collected into the shared `diags` vec.
fn build_field_checks(
    test: &CkTest,
    parsed: &[(usize, SyntaxNode)],
    linked: &ck_resolve::LinkedProject,
    coherence: &ck_types::ProjectCoherenceTable,
    interner: &mut Interner,
    diags: &mut Vec<Diagnostic>,
) -> ck_types::FieldTypeTable {
    let pages = || {
        parsed.iter().map(|(idx, tree)| ParsedModule {
            tree,
            src: &test.pages[*idx].source,
            module: linked.file_modules[*idx],
        })
    };
    let field_types = build_field_types(pages(), &linked.modules, interner);
    let field_diags =
        check_field_rules(pages(), &linked.modules, coherence, &field_types, interner);
    diags.extend_from_slice(&field_diags);
    field_types
}

/// `TY7`: build the project-global variant-payload cache the per-body walk reads
/// to type a `match` arm's payload binders (`Maybe::Some(s)` ⇒ `s: Int`). A
/// pure cache build — no diagnostics of its own (a payload's own type errors are
/// the declaration site's concern, raised elsewhere).
fn build_payload_cache(
    test: &CkTest,
    parsed: &[(usize, SyntaxNode)],
    linked: &ck_resolve::LinkedProject,
    interner: &mut Interner,
) -> ck_types::PayloadTypeTable {
    let pages = parsed.iter().map(|(idx, tree)| ParsedModule {
        tree,
        src: &test.pages[*idx].source,
        module: linked.file_modules[*idx],
    });
    build_payload_types(pages, &linked.modules, interner)
}

/// TY2: the project-wide signature lift (front-loaded so forward references
/// inside one module resolve to a known `Fn`-shape type). A pure cache build
/// like [`build_payload_cache`]: no diagnostics of its own.
fn lift_signature_cache(
    test: &CkTest,
    parsed: &[(usize, SyntaxNode)],
    linked: &ck_resolve::LinkedProject,
    interner: &mut Interner,
) -> ck_types::SignatureTable {
    let pages = parsed.iter().map(|(idx, tree)| ParsedModule {
        tree,
        src: &test.pages[*idx].source,
        module: linked.file_modules[*idx],
    });
    lift_signatures(pages, &linked.modules, interner)
}

/// `MA2c`: build the project-global receive-set table — each actor's declared
/// `receive<T>` message types, the `.send` check's substrate (E0736) and the
/// receive-body binder's type source. A pure cache build like
/// [`build_payload_cache`]: no diagnostics of its own.
fn build_receive_cache(
    test: &CkTest,
    parsed: &[(usize, SyntaxNode)],
    linked: &ck_resolve::LinkedProject,
    interner: &mut Interner,
) -> ck_types::ReceiveSetTable {
    let pages = parsed.iter().map(|(idx, tree)| ParsedModule {
        tree,
        src: &test.pages[*idx].source,
        module: linked.file_modules[*idx],
    });
    build_receive_sets(pages, &linked.modules, interner)
}

/// Build the project-global spawn-signature table — each actor's `spawn`-slot
/// parameter types, the `<Actor>::spawn(args)` arg-check substrate (E0701 /
/// E0702 / E0738). A pure cache build like [`build_receive_cache`]: no
/// diagnostics of its own.
fn build_spawn_cache(
    test: &CkTest,
    parsed: &[(usize, SyntaxNode)],
    linked: &ck_resolve::LinkedProject,
    interner: &mut Interner,
) -> ck_types::SpawnSigTable {
    let pages = parsed.iter().map(|(idx, tree)| ParsedModule {
        tree,
        src: &test.pages[*idx].source,
        module: linked.file_modules[*idx],
    });
    build_spawn_sigs(pages, &linked.modules, interner)
}

/// A `.ckh` page is a module's public header; every other page (`.ck`) is its
/// impl. This mirrors the two-file split the on-disk loader makes, derived here
/// from the page path's extension.
fn role_of(path: &str) -> FileRole {
    if std::path::Path::new(path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("ckh"))
    {
        FileRole::Header
    } else {
        FileRole::Impl
    }
}
