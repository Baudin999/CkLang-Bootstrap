//! Slice **N7** — test-block resolution (effect-context surface).
//!
//! N3 ([`crate::bodies`]) resolves the bodies that live under [`DeclHead`]
//! ([`fn`], [`const`], and — since N7 — top-level `test fn`). The bundled
//! `test { … }` mock block inside an `effect` declaration is *not* a
//! `DeclHead` (effects live in the project-global effect table, not the
//! module's flat namespace), so its bodies require a parallel pass. That pass
//! lives here.
//!
//! [`resolve_effect_test_block`] is the entry point: for each effect's test
//! block it
//!
//! 1. rejects any actor-only slot (`spawn` / `receive` / `despawn`) the parser
//!    superset-accepted in any test block — effects accept only `state` / `fn`
//!    / `seed fn` members, so **E0307** fires here ([N7 spec][1]).
//! 2. collects the block's members (state fields, seed fns, op fns) into one
//!    flat per-test-block scope, reporting **E0305** on any same-block
//!    duplicate — the locked flat-namespace rule applied to the test-block
//!    level ([N7 spec][1]).
//! 3. resolves each body (state-field initializer, seed-fn body, op-fn body)
//!    against the test-block-item scope threaded as an extra outer frame above
//!    the body's parameters, so a bare reference inside an op body resolves to
//!    a sibling state field / seed fn / op fn before falling back to the
//!    module's symbol table.
//!
//! The same `test { … }` shape inside an *actor* declaration reuses this same
//! lowering when [N8](../docs/impl/resolution/N8-actor-decl.md) lands; this
//! file is the load-bearing reuse N7 enables for that slice.
//!
//! [1]: ../../../../docs/impl/resolution/N7-test-decl.md
//!
//! [`DeclHead`]: ck_syntax::DeclHead
//! [`fn`]: ck_syntax::FnDecl
//! [`const`]: ck_syntax::ConstDecl

use ck_diag::Diagnostic;
use ck_hir::{Interner, ModuleScope};
use ck_span::Span;
use ck_syntax::{EffectDecl, NameToken, SyntaxChild, SyntaxKind, SyntaxNode, TestBlock};

use crate::bodies::{BodyResolver, ResolvedBody, TestBlockItem, resolve_fn};
use crate::{ProjectEffectTable, ProjectModuleTable};

/// Resolve an effect's bundled `test { … }` mock block — the N7 entry point.
///
/// See the module docs for the three steps; this function orchestrates them
/// and appends every resolved body to `bodies` and every diagnostic to
/// `diagnostics`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_effect_test_block(
    eff: EffectDecl<'_>,
    block: TestBlock<'_>,
    src: &str,
    scope: &ModuleScope,
    modules: &ProjectModuleTable,
    effects: &ProjectEffectTable,
    interner: &mut Interner,
    bodies: &mut Vec<ResolvedBody>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let effect_kw_span = first_effect_keyword_span(eff.node()).unwrap_or(eff.node().span);

    // Only `spawn` / `receive` keep distinct keyword-slot node kinds, so they
    // are the ones detectable by kind here; `fn despawn` / `fn http` are
    // ordinary `fn`s (indistinguishable from any test op) and no longer flagged.
    for kind in [SyntaxKind::SpawnSlot, SyntaxKind::ReceiveSlot] {
        for slot in block.members_of_kind(kind) {
            let kw_span = leading_keyword_span(slot).unwrap_or(slot.span);
            diagnostics.push(actor_slot_in_effect_test_block(
                kind,
                kw_span,
                effect_kw_span,
            ));
        }
    }

    let item_scope = collect_test_block_items(block, src, interner, diagnostics);

    if let Some(state) = block.state_block() {
        for field in state.fields() {
            if let Some(value) = field.value() {
                let mut resolver = BodyResolver::new(src, scope, modules, effects, interner);
                resolver.push_outer_bindings(&item_scope);
                resolver.resolve_expr(value);
                bodies.push(resolver.finish(diagnostics));
            }
        }
    }
    for seed in block.seed_fns() {
        if let Some(inner) = seed.inner_fn() {
            let mut resolver = BodyResolver::new(src, scope, modules, effects, interner);
            resolver.push_outer_bindings(&item_scope);
            resolve_fn(&mut resolver, inner);
            bodies.push(resolver.finish(diagnostics));
        }
    }
    for op in block.op_fns() {
        let mut resolver = BodyResolver::new(src, scope, modules, effects, interner);
        resolver.push_outer_bindings(&item_scope);
        resolve_fn(&mut resolver, op);
        bodies.push(resolver.finish(diagnostics));
    }
}

/// Resolve an actor's bundled `test { … }` mock slot — the entry point N8
/// reuses ([N7][1] is the same shape, different parent). Unlike
/// [`resolve_effect_test_block`], this skips the E0307 actor-slot check
/// (actor-only slots inside an actor's test block are legitimate mock
/// overrides — see the [actor `test` slot][2]) and threads the actor's
/// per-actor item scope as an outer frame above the per-test-block scope, so
/// a bare reference inside an op body resolves to a sibling state field /
/// seed fn / op fn first, then to the actor's items (state / consts /
/// helpers), then to the module.
///
/// [1]: ../../../../docs/impl/resolution/N7-test-decl.md
/// [2]: ../../../../docs/actors.md
#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_actor_test_block(
    block: TestBlock<'_>,
    src: &str,
    scope: &ModuleScope,
    modules: &ProjectModuleTable,
    effects: &ProjectEffectTable,
    interner: &mut Interner,
    actor_items: &[TestBlockItem],
    bodies: &mut Vec<ResolvedBody>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let item_scope = collect_test_block_items(block, src, interner, diagnostics);

    if let Some(state) = block.state_block() {
        for field in state.fields() {
            if let Some(value) = field.value() {
                let mut resolver = BodyResolver::new(src, scope, modules, effects, interner);
                resolver.push_outer_bindings(actor_items);
                resolver.push_outer_bindings(&item_scope);
                resolver.resolve_expr(value);
                bodies.push(resolver.finish(diagnostics));
            }
        }
    }
    for seed in block.seed_fns() {
        if let Some(inner) = seed.inner_fn() {
            let mut resolver = BodyResolver::new(src, scope, modules, effects, interner);
            resolver.push_outer_bindings(actor_items);
            resolver.push_outer_bindings(&item_scope);
            resolve_fn(&mut resolver, inner);
            bodies.push(resolver.finish(diagnostics));
        }
    }
    for op in block.op_fns() {
        let mut resolver = BodyResolver::new(src, scope, modules, effects, interner);
        resolver.push_outer_bindings(actor_items);
        resolver.push_outer_bindings(&item_scope);
        resolve_fn(&mut resolver, op);
        bodies.push(resolver.finish(diagnostics));
    }
}

/// Resolve just an effect mock's **operation-fn bodies** — the resolution half
/// of the driver's E2 test-mock dispatch. Returns one [`ResolvedBody`] per
/// [`TestBlock::op_fns`], in that iterator's source order, so the driver can
/// pair each with its `FnDecl` and lower it as the mock implementation an
/// interface op dispatches to inside a test.
///
/// State fields and `seed fn`s participate in the shared per-test-block item
/// scope (so an op body may name a sibling), but their bodies are **not**
/// returned — E2 dispatches only the op fns (mock-owned state is E3, mutation
/// E4). This is the same per-op resolution [`resolve_effect_test_block`] runs
/// (item scope threaded above the body), narrowed to the op fns and returning
/// them to the caller rather than appending into a mixed arena. Any E0305
/// duplicate-member diagnostic is appended to `diagnostics`; the front-end gate
/// already surfaced it, so the driver treats a non-empty set as a compile error.
#[must_use]
pub fn resolve_effect_mock_op_bodies(
    block: TestBlock<'_>,
    src: &str,
    scope: &ModuleScope,
    modules: &ProjectModuleTable,
    effects: &ProjectEffectTable,
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<ResolvedBody> {
    let item_scope = collect_test_block_items(block, src, interner, diagnostics);
    let mut bodies = Vec::new();
    for op in block.op_fns() {
        let mut resolver = BodyResolver::new(src, scope, modules, effects, interner);
        resolver.push_outer_bindings(&item_scope);
        resolve_fn(&mut resolver, op);
        bodies.push(resolver.finish(diagnostics));
    }
    bodies
}

/// Resolve just an effect mock's **`seed fn` bodies** — the resolution half of
/// the driver's E4 seed execution. Returns one [`ResolvedBody`] per
/// [`TestBlock::seed_fns`], in that iterator's source order, so the driver can
/// pair each with its `SeedFn` decl and lower it as a setup helper run once at
/// test entry (before the test body — [seed is setup-only][seed]).
///
/// Like [`resolve_effect_mock_op_bodies`], every test-block member participates
/// in the shared per-test-block item scope (so a seed body may name a sibling
/// state field to mutate), but only the seed-fn bodies are returned. Any E0305
/// duplicate diagnostic is appended to `diagnostics` (the front-end gate already
/// surfaced it).
///
/// [seed]: ../../../../docs/effects.md
#[must_use]
pub fn resolve_effect_mock_seed_bodies(
    block: TestBlock<'_>,
    src: &str,
    scope: &ModuleScope,
    modules: &ProjectModuleTable,
    effects: &ProjectEffectTable,
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<ResolvedBody> {
    let item_scope = collect_test_block_items(block, src, interner, diagnostics);
    let mut bodies = Vec::new();
    for seed in block.seed_fns() {
        if let Some(inner) = seed.inner_fn() {
            let mut resolver = BodyResolver::new(src, scope, modules, effects, interner);
            resolver.push_outer_bindings(&item_scope);
            resolve_fn(&mut resolver, inner);
            bodies.push(resolver.finish(diagnostics));
        }
    }
    bodies
}

/// Resolve just an effect mock's **`state` field initializers** — the
/// resolution half of the driver's E3 mock-state region (mutation-free read).
/// Returns one [`ResolvedBody`] per [`ck_syntax::StateField`] *that carries an
/// initializer*, in `state { }` declaration order, so the driver can pair each
/// with its field name + value node and lower it as the region's field-slot
/// initializer.
///
/// Like [`resolve_effect_mock_op_bodies`], every test-block member (state
/// fields, `seed fn`s, op fns) participates in the shared per-test-block item
/// scope — so an initializer may name a sibling — but only the state-field
/// initializer bodies are returned. A field with no `= value` contributes no
/// body (its index is skipped); the driver reads the field values off the same
/// CST, so the returned bodies align with the initializer-bearing fields in
/// order. Any E0305 duplicate diagnostic is appended to `diagnostics` (the
/// front-end gate already surfaced it).
#[must_use]
pub fn resolve_effect_mock_state(
    block: TestBlock<'_>,
    src: &str,
    scope: &ModuleScope,
    modules: &ProjectModuleTable,
    effects: &ProjectEffectTable,
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<ResolvedBody> {
    let item_scope = collect_test_block_items(block, src, interner, diagnostics);
    let mut bodies = Vec::new();
    let Some(state) = block.state_block() else {
        return bodies;
    };
    for field in state.fields() {
        let Some(value) = field.value() else {
            continue;
        };
        let mut resolver = BodyResolver::new(src, scope, modules, effects, interner);
        resolver.push_outer_bindings(&item_scope);
        resolver.resolve_expr(value);
        bodies.push(resolver.finish(diagnostics));
    }
    bodies
}

/// Walk a test block's members, intern every member name, and report
/// **E0305** for any same-block duplicate. Returns the unique items in source
/// order; on a duplicate, the *first* binding is kept (mirroring N3's
/// same-frame rule).
fn collect_test_block_items(
    block: TestBlock<'_>,
    src: &str,
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<TestBlockItem> {
    let mut items: Vec<TestBlockItem> = Vec::new();
    if let Some(state) = block.state_block() {
        for field in state.fields() {
            push_item(field.name(), src, interner, diagnostics, &mut items);
        }
    }
    for seed in block.seed_fns() {
        push_item(seed.name(), src, interner, diagnostics, &mut items);
    }
    for op in block.op_fns() {
        push_item(op.name(), src, interner, diagnostics, &mut items);
    }
    items
}

/// Intern `tok`'s text and append it to `items`, or emit **E0305** if a
/// member of the same name already exists in this test block (keeping the
/// first binding).
fn push_item(
    tok: Option<NameToken>,
    src: &str,
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
    items: &mut Vec<TestBlockItem>,
) {
    let Some(tok) = tok else { return };
    let text = tok.text(src);
    let sym = interner.intern(text);
    if let Some(existing) = items.iter().find(|i| i.name == sym) {
        diagnostics.push(duplicate_test_block_item(text, tok.span, existing.span));
        return;
    }
    items.push(TestBlockItem {
        name: sym,
        span: tok.span,
    });
}

/// Span of the leading `effect` keyword on an [`EffectDecl`] node — the
/// secondary-label target for **E0307**.
fn first_effect_keyword_span(node: &SyntaxNode) -> Option<Span> {
    node.children.iter().find_map(|c| match c {
        SyntaxChild::Token(t) if t.kind == SyntaxKind::Effect => Some(t.span),
        _ => None,
    })
}

/// Span of the first non-trivia leading keyword on `node` — the `spawn` /
/// `receive` / `despawn` token whose presence in an effect's test block is
/// the **E0307** primary.
fn leading_keyword_span(node: &SyntaxNode) -> Option<Span> {
    node.children.iter().find_map(|c| match c {
        SyntaxChild::Token(t)
            if !matches!(
                t.kind,
                SyntaxKind::Whitespace
                    | SyntaxKind::Newline
                    | SyntaxKind::LineComment
                    | SyntaxKind::BlockComment
                    | SyntaxKind::DocComment
                    | SyntaxKind::ProseBlock
            ) =>
        {
            Some(t.span)
        }
        _ => None,
    })
}

/// Build the **E0305** diagnostic for a same-test-block duplicate item (a
/// state field, seed fn, or op fn that re-uses an earlier sibling's name).
fn duplicate_test_block_item(name: &str, duplicate_span: Span, original_span: Span) -> Diagnostic {
    Diagnostic::error(
        "E0305",
        format!("duplicate binding `{name}` in the same scope"),
        duplicate_span,
    )
    .with_label(original_span, format!("`{name}` first bound here"))
}

/// Build the **E0307** diagnostic: an actor-only keyword slot (`spawn` /
/// `receive`) appears in an effect's `test { … }` block, where only `state` /
/// `fn` / `seed fn` are legal. The label points at the enclosing `effect`
/// keyword. (`despawn` / `http` are ordinary `fn`s since the actor phase and
/// are no longer actor-only slots.)
fn actor_slot_in_effect_test_block(
    kind: SyntaxKind,
    kw_span: Span,
    effect_kw_span: Span,
) -> Diagnostic {
    let kw = match kind {
        SyntaxKind::SpawnSlot => "spawn",
        _ => "receive",
    };
    Diagnostic::error(
        "E0307",
        format!(
            "`{kw}` is an actor slot; an effect's `test {{ … }}` block accepts only `state`, `fn`, and `seed fn` members",
        ),
        kw_span,
    )
    .with_label(effect_kw_span, "inside this effect declaration")
}

#[cfg(test)]
mod tests {
    use crate::bodies::resolve_module_bodies;
    use crate::{FileRole, ModuleFile, ProjectEffectTable, ResolvedModule, link_project};
    use ck_hir::{Interner, ItemRef, Resolution};
    use ck_lex::lex;
    use ck_parser::parse;
    use ck_span::FileId;

    /// Run the real N1 + link + N3/N7 pipeline on one page and return its
    /// resolved-module output.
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
        assert!(linked.diagnostics.is_empty(), "{:?}", linked.diagnostics);
        let (_, scope) = linked.modules.iter().next().expect("one module");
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

    #[test]
    fn top_level_test_fn_registers_as_fn_with_test_marker() {
        // A top-level `test fn` participates in the flat top-level namespace
        // (as a regular Fn from the module's view) but its FnData carries
        // `kind: Test` so the test runner can filter it.
        let src = "mod M\ntest fn greet(l: Log) { go() }\nfn go() {}\n";
        let (out, mut interner) = resolve(src);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        // `greet` body resolved: parameter `l` is bound, bare `go` resolves
        // to the module-level fn.
        let body = &out.bodies[0];
        assert_eq!(body.locals.len(), 1, "the parameter `l` is bound");
        let item_refs: Vec<_> = body
            .resolutions
            .values()
            .filter(|r| matches!(r, Resolution::Item(ItemRef::Fn(_))))
            .collect();
        assert_eq!(item_refs.len(), 1, "bare `go` resolves to module-level fn");
        // The fixture allocates exactly two FnIds; the one carrying name
        // `greet` is marked Test, the other Regular.
        let greet = interner.intern("greet");
        let mut saw_test_marker = false;
        for raw in 0..2u32 {
            let data = interner.fn_data(ck_hir::FnId(raw));
            if data.name == greet {
                assert_eq!(data.kind, ck_hir::FnKind::Test);
                saw_test_marker = true;
            } else {
                assert_eq!(data.kind, ck_hir::FnKind::Regular);
            }
        }
        assert!(saw_test_marker, "the `greet` test fn carries kind: Test");
    }

    #[test]
    fn duplicate_top_level_test_and_fn_fires_e0304() {
        // Two top-level decls of `f` collide under the flat namespace,
        // regardless of whether one of them is a `test fn`.
        let src = "mod M\nfn f() {}\ntest fn f(l: Log) {}\n";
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
        assert_eq!(linked.diagnostics.len(), 1);
        assert_eq!(linked.diagnostics[0].code, "E0304");
    }

    #[test]
    fn effect_test_block_resolves_state_and_op_refs_via_item_scope() {
        // The state field `entries` is referenced inside the op-fn body and
        // the seed-fn body. Both must resolve cleanly via the test-block-item
        // scope; no diagnostic surfaces.
        let src = "mod M\neffect Log {\n  fn info(line: String) -> Unit\n  test {\n    state { entries: Int = 0 }\n    fn info(line: String) -> Unit { entries }\n    seed fn clear() -> Unit { entries }\n  }\n}\n";
        let (out, _) = resolve(src);
        assert!(
            out.diagnostics.is_empty(),
            "expected clean resolution: {:?}",
            out.diagnostics
        );
        // Three bodies came out of the test block (state init + op `info` +
        // seed `clear`), each carrying its own local for `entries`.
        assert!(
            out.bodies.len() >= 3,
            "state init + op + seed each contributes one body"
        );
    }

    #[test]
    fn effect_test_block_duplicate_member_fires_e0305() {
        // Two same-named members inside one test block (a state field and an
        // op `entries`) collide under the flat per-test-block scope.
        let src = "mod M\neffect E {\n  fn entries(line: String) -> Unit\n  test {\n    state { entries: Int = 0 }\n    fn entries(line: String) -> Unit {}\n  }\n}\n";
        let (out, _) = resolve(src);
        let codes: Vec<&str> = out.diagnostics.iter().map(|d| d.code).collect();
        assert!(
            codes.contains(&"E0305"),
            "expected E0305 on the duplicate `entries`: {:?}",
            out.diagnostics
        );
    }

    #[test]
    fn actor_slot_in_effect_test_block_fires_e0307() {
        // The parser superset-accepts `spawn` inside any test block; the
        // resolver rejects it for an effect-context block with E0307. The
        // diagnostic points at the offending `spawn` keyword and labels the
        // enclosing `effect` keyword.
        let src = "mod M\neffect E {\n  fn op() -> Unit\n  test {\n    state {}\n    spawn() -> Unit {}\n  }\n}\n";
        let (out, _) = resolve(src);
        let e0307: Vec<_> = out
            .diagnostics
            .iter()
            .filter(|d| d.code == "E0307")
            .collect();
        assert_eq!(e0307.len(), 1, "diagnostics: {:?}", out.diagnostics);
        let d = e0307[0];
        assert_eq!(d.labels.len(), 1, "has a secondary label");
        // Label points before the primary (the `effect` keyword precedes the
        // `spawn` slot in source).
        assert!(d.labels[0].span.start < d.span.start);
    }
}
