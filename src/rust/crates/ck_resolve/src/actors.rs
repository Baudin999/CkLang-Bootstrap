//! Slice **N8** — actor declaration and the per-actor item scope.
//!
//! [`resolve_actor_decl`] is the entry point. For each [`ActorDecl`] in the
//! module's source file it
//!
//! 1. collects the per-actor item scope (state fields, root consts, helper
//!    `fn`s) into a flat per-actor frame — same-actor duplicates fire
//!    **E0305** (uniform with the test-block flat scope from
//!    [`crate::test_blocks`], `docs/impl/resolution/N8-actor-decl.md`).
//! 2. lowers every slot body through the same body-resolution machinery
//!    [N3](../docs/impl/resolution/N3-local-scope-resolution.md) drives — the
//!    actor item scope is threaded as an outer frame above the body's
//!    parameters, so a bare reference inside a `spawn` body resolves to a
//!    sibling state field before falling back to the module's symbol table.
//! 3. fires **E0306** when an actor declares more than one `spawn` or more
//!    than one `despawn` slot ([actor slot model][1]); `receive<T>` and `http`
//!    are *not* single-kind slots — their per-message and per-route checks
//!    belong to later stages.
//! 4. delegates the actor's bundled `test { … }` slot to
//!    [`crate::test_blocks::resolve_actor_test_block`], reusing N7's machinery
//!    with the actor's item scope threaded above the per-test-block scope.
//!
//! [1]: ../../../../docs/actors.md#the-actor-slot-model

use ck_diag::Diagnostic;
use ck_hir::{ActorId, FnData, FnKind, Interner, ItemRef, ModuleScope};
use ck_span::Span;
use ck_syntax::{
    ActorDecl, ActorMethodSlot, NameToken, ReceiveSlot, SyntaxChild, SyntaxKind, SyntaxNode,
};

use crate::bodies::{BodyResolver, Resolution, ResolvedBody, TestBlockItem, resolve_fn};
use crate::paths::{PathCx, not_in_namespace, unresolved_head};
use crate::{ProjectEffectTable, ProjectModuleTable};
use std::collections::BTreeMap;

/// Mint one [`ck_hir::FnId`] per fn-shaped actor slot (`fn spawn` / `fn despawn`
/// / `fn http`) — the slot-fn law, the actor mirror of
/// [`crate::collect_impl_method_fns`]. Keyed both by name-span
/// ([`Interner::register_slot_fn`], for CST re-derivation by later stages) and by
/// `(ActorId, slot)` ([`Interner::register_actor_slot`], for `Actor::slot` path
/// resolution). `receive` slots keep the span-keyed `slot_bodies` channel (their
/// `<Msg>` receive-set typing is a separate path).
pub(crate) fn collect_actor_slot_fns(
    actor_decl: ActorDecl<'_>,
    actor_id: ActorId,
    src: &str,
    interner: &mut Interner,
) {
    let slots = actor_decl
        .spawn_slots(src)
        .chain(actor_decl.despawn_slots(src))
        .chain(actor_decl.http_slots(src));
    for slot in slots {
        let Some(name) = slot.name() else {
            continue;
        };
        let sym = interner.intern(name.text(src));
        // Keep-first on a duplicate slot name (two `fn spawn` — E0306 already
        // diagnoses it): the `(ActorId, slot)` registry holds the first, so a
        // later same-named slot is not re-registered (which would double-insert).
        if interner.actor_slot(actor_id, sym).is_some() {
            continue;
        }
        let fn_id = interner.alloc_fn(FnData {
            name: sym,
            span: name.span,
            kind: FnKind::Regular,
        });
        interner.register_slot_fn(name.span, fn_id);
        interner.register_actor_slot(actor_id, sym, fn_id);
    }
    // A `receive` slot joins the same slot-fn spine (owner, 2026-07-22): it is a
    // callable fn the supervisor reaches as `Actor::receive(msg)`, so it mints a
    // `FnId` exactly like `spawn`. A receive slot has no name `Ident`, so its
    // stable key is the `receive` keyword span (`key_span`); it registers under
    // the interned name `receive`. EACH slot mints its own span-keyed `FnId` (the
    // per-slot handler the message-type → handler dispatch routes onto — an actor
    // may accept several message types, `receive<Inc>` + `receive<Report>`); the
    // name-keyed `(actor, "receive")` registry keeps first only (it panics on a
    // double register, and the by-type dispatch reads the span-keyed `slot_fn`).
    let receive_sym = interner.intern("receive");
    for slot in actor_decl.receive_slots() {
        let Some(key) = slot.key_span() else {
            continue;
        };
        let fn_id = interner.alloc_fn(FnData {
            name: receive_sym,
            span: key,
            kind: FnKind::Regular,
        });
        interner.register_slot_fn(key, fn_id);
        if interner.actor_slot(actor_id, receive_sym).is_none() {
            interner.register_actor_slot(actor_id, receive_sym, fn_id);
        }
    }
}

/// Resolve an `Actor::slot` access (the slot-fn law): the slot name is `segs`
/// at `slot_idx` (1 for same-module `Actor::slot`, 2 for cross-module
/// `Module::Actor::slot`); its minted `FnId` is looked up in
/// [`Interner::actor_slot`]. A missing slot segment (trailing `::`, already
/// parser-diagnosed) is silently unresolved; an unknown slot is **E0301**; a
/// stray following segment is **E0301** (a slot is terminal).
pub(crate) fn resolve_actor_slot(
    cx: &PathCx,
    actor_id: ActorId,
    segs: &[NameToken],
    slot_idx: usize,
    interner: &mut Interner,
    diags: &mut Vec<Diagnostic>,
) -> Resolution {
    let Some(slot_seg) = segs.get(slot_idx) else {
        return Resolution::Unresolved;
    };
    let slot_sym = interner.intern(slot_seg.text(cx.src));
    let Some(fn_id) = interner.actor_slot(actor_id, slot_sym) else {
        let actor_name = interner
            .resolve(interner.actor_data(actor_id).name)
            .to_owned();
        diags.push(not_in_namespace(
            slot_seg.text(cx.src),
            "actor",
            &actor_name,
            slot_seg.span,
        ));
        return Resolution::Unresolved;
    };
    // A slot is terminal — a further segment cannot be navigated.
    if segs.len() > slot_idx + 1 {
        let seg = segs[slot_idx + 1];
        diags.push(unresolved_head(seg.text(cx.src), seg.span));
        return Resolution::Unresolved;
    }
    Resolution::Item(ItemRef::Fn(fn_id))
}

/// Read-only inputs shared across every actor-resolution helper. Bundling
/// them keeps the per-helper signatures terse and lets the dispatcher in
/// [`resolve_actor_decl`] stay under the R4 function-LoC cap. The mutable
/// outputs (`interner`, `bodies`, `diagnostics`) stay separate so disjoint
/// borrows (interner-into-resolver while pushing onto bodies) keep working.
struct ResolveCx<'a> {
    src: &'a str,
    scope: &'a ModuleScope,
    modules: &'a ProjectModuleTable,
    effects: &'a ProjectEffectTable,
    item_scope: &'a [TestBlockItem],
}

impl<'a> ResolveCx<'a> {
    /// Build a fresh [`BodyResolver`] with the actor item scope pushed as its
    /// outer frame — the starting state every slot body resolves from.
    fn new_resolver<'r>(&self, interner: &'r mut Interner) -> BodyResolver<'r>
    where
        'a: 'r,
    {
        let mut resolver =
            BodyResolver::new(self.src, self.scope, self.modules, self.effects, interner);
        resolver.push_outer_bindings(self.item_scope);
        resolver
    }
}

/// Resolve one actor's slot bodies and emit any per-actor diagnostics.
///
/// `bodies` and `diagnostics` accumulate across every body the actor
/// contributes (state-field initializers, root-const initializers, slot
/// bodies, helper bodies, and the contained `test { … }` block).
#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_actor_decl(
    actor: ActorDecl<'_>,
    src: &str,
    scope: &ModuleScope,
    modules: &ProjectModuleTable,
    effects: &ProjectEffectTable,
    interner: &mut Interner,
    bodies: &mut Vec<ResolvedBody>,
    diagnostics: &mut Vec<Diagnostic>,
    field_defaults: &mut BTreeMap<Span, ResolvedBody>,
    slot_bodies: &mut BTreeMap<Span, ResolvedBody>,
    bodies_by_fn: &mut std::collections::HashMap<ck_hir::FnId, usize>,
) {
    let item_scope = collect_actor_item_scope(actor, src, interner, diagnostics);
    diagnose_duplicate_single_kind_slots(actor, src, diagnostics);

    let cx = ResolveCx {
        src,
        scope,
        modules,
        effects,
        item_scope: &item_scope,
    };

    resolve_state_initializers(actor, &cx, interner, bodies, diagnostics, field_defaults);
    resolve_root_consts(actor, &cx, interner, bodies, diagnostics);
    for slot in actor.spawn_slots(src) {
        resolve_method_slot(slot, &cx, interner, bodies, diagnostics, bodies_by_fn);
    }
    for slot in actor.despawn_slots(src) {
        resolve_method_slot(slot, &cx, interner, bodies, diagnostics, bodies_by_fn);
    }
    for slot in actor.http_slots(src) {
        resolve_method_slot(slot, &cx, interner, bodies, diagnostics, bodies_by_fn);
    }
    for slot in actor.receive_slots() {
        resolve_receive_slot(
            slot,
            &cx,
            interner,
            bodies,
            diagnostics,
            slot_bodies,
            bodies_by_fn,
        );
    }
    for helper in actor.helper_fns(src) {
        let mut resolver = cx.new_resolver(interner);
        resolve_fn(&mut resolver, helper);
        bodies.push(resolver.finish(diagnostics));
    }
    if let Some(block) = actor.test_block() {
        crate::test_blocks::resolve_actor_test_block(
            block,
            src,
            scope,
            modules,
            effects,
            interner,
            &item_scope,
            bodies,
            diagnostics,
        );
    }
}

/// Resolve each `state { f: T = expr, … }` field's initializer expression
/// against the per-actor item scope.
fn resolve_state_initializers(
    actor: ActorDecl<'_>,
    cx: &ResolveCx<'_>,
    interner: &mut Interner,
    bodies: &mut Vec<ResolvedBody>,
    diagnostics: &mut Vec<Diagnostic>,
    field_defaults: &mut BTreeMap<Span, ResolvedBody>,
) {
    let Some(state) = actor.state_block() else {
        return;
    };
    for field in state.fields() {
        if let Some(value) = field.value() {
            let mut resolver = cx.new_resolver(interner);
            resolver.resolve_expr(value);
            // Resolve once; diagnostics are pushed once. The state default is
            // both an eval-visible body (the `bodies` arena, as before) and a
            // TY6 type-check target (the span-keyed `field_defaults` channel,
            // so the same walk that types record defaults types these too).
            let body = resolver.finish(diagnostics);
            field_defaults.insert(value.span, body.clone());
            bodies.push(body);
        }
    }
}

/// Resolve each `const Name = Expr` actor-root slot's initializer body.
fn resolve_root_consts(
    actor: ActorDecl<'_>,
    cx: &ResolveCx<'_>,
    interner: &mut Interner,
    bodies: &mut Vec<ResolvedBody>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for const_slot in actor.root_consts() {
        if let Some(value) = const_slot.value() {
            let mut resolver = cx.new_resolver(interner);
            resolver.resolve_expr(value);
            bodies.push(resolver.finish(diagnostics));
        }
    }
}

/// Resolve a fn-shaped `spawn` / `despawn` / `http` slot body: push the actor
/// item scope, push the slot's parameter frame, bind each parameter, walk the
/// body, finish. The finished body joins the ordinary `FnId` spine (the slot-fn
/// law) — it is pushed onto the `bodies` arena and recorded in `bodies_by_fn`
/// under the slot's minted `FnId` (re-derived from the slot's name-token span,
/// the [`Interner::slot_fn`] handle N1 minted), exactly as an impl method's body
/// is. A slot whose `FnId` N1 never minted (a nameless, parser-recovered slot)
/// is still resolved (diagnostics flow) but not indexed.
fn resolve_method_slot(
    slot: ActorMethodSlot<'_>,
    cx: &ResolveCx<'_>,
    interner: &mut Interner,
    bodies: &mut Vec<ResolvedBody>,
    diagnostics: &mut Vec<Diagnostic>,
    bodies_by_fn: &mut std::collections::HashMap<ck_hir::FnId, usize>,
) {
    let fn_id = slot.name().and_then(|name| interner.slot_fn(name.span));
    let mut resolver = cx.new_resolver(interner);
    resolver.push_frame();
    for param in slot.params() {
        resolver.bind(param.name());
    }
    if let Some(body) = slot.body() {
        resolver.resolve_expr(body);
    }
    resolver.pop_frame();
    let finished_body = resolver.finish(diagnostics);
    if let Some(fn_id) = fn_id {
        bodies_by_fn.insert(fn_id, bodies.len());
    }
    bodies.push(finished_body);
}

/// Resolve a `receive<T>(pattern) { … }` slot. The pattern binds one or more
/// names into the slot body's outermost scope frame; the message-type generic
/// argument `T` is a type-position reference lifted by the type stage (`MA2c` —
/// [`ck_types`]' receive-set builder and receive-body checker read it).
///
/// The ambient **`sender`** — "the actor that sent the current message, as an
/// opaque `Actor<_>`" (`docs/actors.md` · "Inside any receive") — is bound
/// first, as a synthetic local anchored on the `receive` keyword, so a reply
/// (`sender.send(count)`) resolves. The ambient **`stop`** — "terminate the
/// actor" (`docs/actors.md` · "Inside any receive") — is bound next, the same
/// way, so `stop()` resolves as a zero-arg `-> Unit` callee (the type stage
/// seeds its `Fn` type; with no scheduler yet the actor is one-shot, so the
/// call is a no-op that evaluates to `Unit`). `self` is NOT bound yet: it
/// stays an honest E0301 until its slice lands.
///
/// The finished body is pushed onto the `bodies` arena (as before) **and**
/// recorded in the span-keyed `slot_bodies` side-channel (keyed by the body
/// block's span, the [`resolve_method_slot`] convention) so the type stage can
/// pair each receive body with its slot CST without a positional cursor.
fn resolve_receive_slot(
    slot: ReceiveSlot<'_>,
    cx: &ResolveCx<'_>,
    interner: &mut Interner,
    bodies: &mut Vec<ResolvedBody>,
    diagnostics: &mut Vec<Diagnostic>,
    slot_bodies: &mut BTreeMap<Span, ResolvedBody>,
    bodies_by_fn: &mut std::collections::HashMap<ck_hir::FnId, usize>,
) {
    let receive_kw_span =
        leading_token_span(slot.node(), SyntaxKind::Receive).unwrap_or(slot.node().span);
    let mut resolver = cx.new_resolver(interner);
    resolver.push_frame();
    resolver.bind_synthetic("sender", receive_kw_span);
    resolver.bind_synthetic("stop", receive_kw_span);
    if let Some(pattern) = slot.pattern() {
        resolver.bind_pattern_node(pattern);
    }
    let body_span = slot.body().map(|b| b.span);
    if let Some(body) = slot.body() {
        resolver.resolve_expr(body);
    }
    resolver.pop_frame();
    let finished_body = resolver.finish(diagnostics);
    if let Some(span) = body_span {
        slot_bodies.insert(span, finished_body.clone());
    }
    // The slot-fn law (owner, 2026-07-22): a `receive` slot mints a `FnId`
    // (keyed by its `receive` keyword span, `N1`'s `register_slot_fn`), so its
    // body also joins the ordinary `FnId` spine — recorded in `bodies_by_fn`
    // under that id, exactly as a `spawn` slot's body is, so driver discovery
    // (`fn_decls_by_id` / the cross-module fixpoint) locates + lowers it when the
    // supervisor calls `Actor::receive(msg)`.
    if let Some(fn_id) = interner.slot_fn(receive_kw_span) {
        bodies_by_fn.insert(fn_id, bodies.len());
    }
    bodies.push(finished_body);
}

/// Walk the actor's body once to collect the per-actor item scope. Duplicate
/// names inside one actor fire **E0305** (the flat-namespace rule from
/// [N1](../docs/impl/resolution/N1-hir-symbol-table.md) applied to the
/// per-actor level), keeping the first binding.
fn collect_actor_item_scope(
    actor: ActorDecl<'_>,
    src: &str,
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<TestBlockItem> {
    let mut items: Vec<TestBlockItem> = Vec::new();
    if let Some(state) = actor.state_block() {
        for field in state.fields() {
            push_item(field.name(), src, interner, diagnostics, &mut items);
        }
    }
    for const_slot in actor.root_consts() {
        push_item(const_slot.name(), src, interner, diagnostics, &mut items);
    }
    for helper in actor.helper_fns(src) {
        push_item(helper.name(), src, interner, diagnostics, &mut items);
    }
    items
}

/// Intern `tok`'s text and append it to `items`, or emit **E0305** if the
/// same name is already bound in the per-actor item scope (keeping the first
/// binding so later body references still resolve).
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
        diagnostics.push(duplicate_actor_item(text, tok.span, existing.span));
        return;
    }
    items.push(TestBlockItem {
        name: sym,
        span: tok.span,
    });
}

/// Emit **E0306** for every second-or-later `spawn` / `despawn` slot. The
/// primary points at the slot's keyword; the secondary label points at the
/// first slot's keyword (`"first declared here"`). Per the
/// [actor slot model][1], `spawn` and `despawn` are each "exactly one"; the
/// polymorphic slots (`receive<T>`, `http`, helper fns) are not subject to
/// this check.
///
/// [1]: ../../../../docs/actors.md#the-actor-slot-model
fn diagnose_duplicate_single_kind_slots(
    actor: ActorDecl<'_>,
    src: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    // `spawn` and `despawn` are both de-keyworded `FnDecl`s: anchor E0306 on
    // the slot's name `Ident`.
    diagnose_single_kind(
        actor.spawn_slots(src).map(ActorMethodSlot::node),
        "spawn",
        SyntaxKind::Ident,
        diagnostics,
    );
    diagnose_single_kind(
        actor.despawn_slots(src).map(ActorMethodSlot::node),
        "despawn",
        SyntaxKind::Ident,
        diagnostics,
    );
}

/// Fire E0306 on every slot past the first in `slots`. `kw` is the slot name;
/// `anchor_kind` is the token to anchor on — `Spawn` for a `SpawnSlot`, or the
/// name `Ident` for a de-keyworded `fn despawn`.
fn diagnose_single_kind<'a, I>(
    slots: I,
    kw: &'static str,
    anchor_kind: SyntaxKind,
    diagnostics: &mut Vec<Diagnostic>,
) where
    I: IntoIterator<Item = &'a SyntaxNode>,
{
    let mut first_span: Option<Span> = None;
    for slot in slots {
        let anchor = leading_token_span(slot, anchor_kind).unwrap_or(slot.span);
        match first_span {
            None => first_span = Some(anchor),
            Some(first) => diagnostics.push(duplicate_actor_slot(kw, anchor, first)),
        }
    }
}

/// Span of the first direct token child of `node` whose kind is `kind`.
fn leading_token_span(node: &SyntaxNode, kind: SyntaxKind) -> Option<Span> {
    node.children.iter().find_map(|c| match c {
        SyntaxChild::Token(t) if t.kind == kind => Some(t.span),
        _ => None,
    })
}

/// Build the **E0305** diagnostic for a duplicate item in the per-actor item
/// scope (a state field, root const, or helper fn that re-uses an earlier
/// sibling's name). Same shape as [`crate::test_blocks`]'s same-test-block
/// duplicate.
fn duplicate_actor_item(name: &str, duplicate_span: Span, original_span: Span) -> Diagnostic {
    Diagnostic::error(
        "E0305",
        format!("duplicate binding `{name}` in the same scope"),
        duplicate_span,
    )
    .with_label(original_span, format!("`{name}` first bound here"))
}

/// Build the **E0306** diagnostic: an actor declared more than one of a
/// single-kind slot (`spawn` or `despawn`). Primary on the second occurrence's
/// keyword, secondary label "first declared here" on the first.
fn duplicate_actor_slot(kw: &str, duplicate_span: Span, original_span: Span) -> Diagnostic {
    Diagnostic::error(
        "E0306",
        format!("duplicate `{kw}` slot — an actor may declare at most one `{kw}`"),
        duplicate_span,
    )
    .with_label(original_span, format!("`{kw}` first declared here"))
}

#[cfg(test)]
mod tests {
    use crate::bodies::resolve_module_bodies;
    use crate::{FileRole, ModuleFile, ProjectEffectTable, ResolvedModule, link_project};
    use ck_hir::{Interner, ItemRef, Resolution};
    use ck_lex::lex;
    use ck_parser::parse;
    use ck_span::FileId;

    /// Run the real N1 + link + N3/N6/N7/N8 pipeline on one page and return
    /// its resolved-module output.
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
    fn actor_registers_as_actor_in_module_scope() {
        // A clean actor with an empty spawn and an empty test block: it
        // takes one slot in the module's flat top-level namespace with
        // ItemRef::Actor, and its spawn body resolves with no diagnostics.
        let src = "mod M\nactor Counter { fn spawn() -> Unit {} test {} }\n";
        let (out, mut interner) = resolve(src);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        // The spawn body lowers to its own body entry (no references, but
        // the resolver still adds an entry).
        assert_eq!(out.bodies.len(), 1, "spawn body is the one resolved body");
        // The actor sits in the module scope as an ItemRef::Actor.
        let counter = interner.intern("Counter");
        // We don't have direct access to scope here; instead verify via the
        // ActorId arena — exactly one actor allocated, named "Counter".
        let data = interner.actor_data(ck_hir::ActorId(0));
        assert_eq!(data.name, counter);
    }

    #[test]
    fn state_field_referenced_inside_spawn_resolves_via_item_scope() {
        // The state field `count` lives in the per-actor item scope. The
        // bare `count` inside the spawn body must resolve to that scope
        // entry (a Local in the resolver model), not E0301.
        let src = "mod M\nactor Counter { state { count: Int = 0 } fn spawn() -> Unit { count } test {} }\n";
        let (out, _) = resolve(src);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        // Two bodies: the state-field initializer (`0`) and the spawn body
        // (`count`).
        assert_eq!(out.bodies.len(), 2);
        // Find the spawn body — it has exactly one reference (`count`).
        let spawn_body = out
            .bodies
            .iter()
            .find(|b| !b.resolutions.is_empty())
            .expect("spawn body has a reference");
        let (_, res) = spawn_body.resolutions.iter().next().expect("one reference");
        assert!(
            matches!(res, Resolution::Local(_)),
            "`count` resolves to a per-actor item-scope local, got {res:?}"
        );
    }

    #[test]
    fn sender_binds_inside_a_receive_body() {
        // MA2c: the ambient `sender` (docs/actors.md · "Inside any receive")
        // is a synthetic local the resolver binds before the message pattern,
        // so a reply resolves as a Local instead of E0301. The receive body
        // is also recorded in the span-keyed `slot_bodies` side-channel so
        // the type stage can pair it with its slot CST.
        let src = "mod M\nactor A { fn spawn() -> Unit {} receive<Int>(m) { sender } test {} }\n";
        let (out, _) = resolve(src);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        // The receive body: three locals (the ambient `sender` and `stop`
        // first, then the binder `m`) and the one `sender` reference resolving
        // to a Local.
        let receive_body = out
            .slot_bodies
            .values()
            .find(|b| b.locals.len() == 3)
            .expect("the receive body is recorded in slot_bodies");
        let (_, res) = receive_body
            .resolutions
            .iter()
            .next()
            .expect("the body references `sender`");
        assert!(
            matches!(res, Resolution::Local(_)),
            "`sender` resolves to the ambient local, got {res:?}"
        );
    }

    #[test]
    fn stop_call_resolves_inside_a_receive_body() {
        // The ambient `stop` (docs/actors.md · "Inside any receive") is a
        // synthetic local the resolver binds alongside `sender`, so `stop()`
        // resolves as a Local callee instead of E0301 — the type stage seeds
        // its zero-arg `-> Unit` Fn type.
        let src = "mod M\nactor A { fn spawn() -> Unit {} receive<Int>(m) { stop() } test {} }\n";
        let (out, _) = resolve(src);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        // The receive body: three locals (`sender`, `stop`, then binder `m`)
        // and the one `stop` reference resolving to a Local.
        let receive_body = out
            .slot_bodies
            .values()
            .find(|b| b.locals.len() == 3)
            .expect("the receive body is recorded in slot_bodies");
        let (_, res) = receive_body
            .resolutions
            .iter()
            .next()
            .expect("the body references `stop`");
        assert!(
            matches!(res, Resolution::Local(_)),
            "`stop` resolves to the ambient local, got {res:?}"
        );
    }

    #[test]
    fn duplicate_spawn_slot_fires_e0306() {
        // Two `spawn` slots in one actor — E0306, primary on the second
        // occurrence, secondary "first declared here" on the first.
        let src = "mod M\nactor Bad { fn spawn() -> Unit {} fn spawn() -> Unit {} test {} }\n";
        let (out, _) = resolve(src);
        let e0306: Vec<_> = out
            .diagnostics
            .iter()
            .filter(|d| d.code == "E0306")
            .collect();
        assert_eq!(e0306.len(), 1, "diagnostics: {:?}", out.diagnostics);
        let d = e0306[0];
        assert_eq!(d.labels.len(), 1, "carries a 'first declared here' label");
        assert!(
            d.labels[0].span.start < d.span.start,
            "label points at the earlier slot"
        );
    }

    #[test]
    fn duplicate_despawn_slot_fires_e0306() {
        // The single-kind rule applies to `despawn` the same way as
        // `spawn`. Two despawns → E0306.
        let src = "mod M\nactor Bad { fn despawn() -> Unit {} fn despawn() -> Unit {} test {} }\n";
        let (out, _) = resolve(src);
        let e0306: Vec<_> = out
            .diagnostics
            .iter()
            .filter(|d| d.code == "E0306")
            .collect();
        assert_eq!(e0306.len(), 1, "diagnostics: {:?}", out.diagnostics);
        assert!(
            e0306[0].message.contains("despawn"),
            "diagnostic names the slot kind: {:?}",
            e0306[0].message
        );
    }

    #[test]
    fn multiple_http_slots_are_legal_no_e0306() {
        // `http` is polymorphic (per-route), so two `http` slots in one
        // actor are fine at N8. Route-collision is a later check.
        let src = "mod M\nactor Routes { fn http() -> Unit {} fn http() -> Unit {} test {} }\n";
        let (out, _) = resolve(src);
        let e0306: Vec<_> = out
            .diagnostics
            .iter()
            .filter(|d| d.code == "E0306")
            .collect();
        assert!(
            e0306.is_empty(),
            "E0306 must not fire for `http`: {:?}",
            out.diagnostics
        );
    }

    #[test]
    fn duplicate_actor_item_name_fires_e0305() {
        // A state field and a helper fn sharing one name collide in the
        // per-actor item scope (flat namespace, like a test block's).
        let src =
            "mod M\nactor A { state { x: Int = 0 } fn x() {} fn spawn() -> Unit {} test {} }\n";
        let (out, _) = resolve(src);
        let e0305: Vec<_> = out
            .diagnostics
            .iter()
            .filter(|d| d.code == "E0305")
            .collect();
        assert_eq!(e0305.len(), 1, "diagnostics: {:?}", out.diagnostics);
    }

    #[test]
    fn actor_collides_with_module_fn_under_e0304() {
        // The flat top-level namespace applies uniformly: a `fn` and an
        // `actor` of the same name are a duplicate, regardless of kind.
        let src = "mod M\nfn Counter() {}\nactor Counter { fn spawn() -> Unit {} test {} }\n";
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
        // The original is a function (the fn came first).
        let rendered = ck_diag::render_file(
            std::slice::from_ref(&linked.diagnostics[0]),
            "/src/M.ck",
            src,
            ck_diag::Style::Plain,
        );
        assert!(
            rendered.contains("first declared here as a function"),
            "{rendered}"
        );
    }

    #[test]
    fn helper_fn_inside_actor_resolves_via_item_scope() {
        // A bare reference to a helper fn from inside spawn must resolve to
        // a per-actor item-scope local, not fall back to the module.
        let src = "mod M\nactor A { fn spawn() -> Unit { tick() } fn tick() -> Unit {} test {} }\n";
        let (out, _) = resolve(src);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        let spawn_body = out
            .bodies
            .iter()
            .find(|b| {
                b.resolutions
                    .values()
                    .any(|r| matches!(r, Resolution::Local(_)))
            })
            .expect("spawn references `tick` as an item-scope local");
        let local_refs: Vec<_> = spawn_body
            .resolutions
            .values()
            .filter(|r| matches!(r, Resolution::Local(_)))
            .collect();
        assert_eq!(local_refs.len(), 1, "the `tick` reference is one Local");
    }

    #[test]
    fn root_const_resolves_inside_spawn() {
        // An actor-root const declared inside the actor is part of the
        // per-actor item scope and resolves as a local inside spawn.
        let src = "mod M\nactor A { const PI = 3 fn spawn() -> Unit { PI } test {} }\n";
        let (out, _) = resolve(src);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        // Two bodies: const initializer (`3`) + spawn body (`PI`).
        assert_eq!(out.bodies.len(), 2);
        let spawn_body = out
            .bodies
            .iter()
            .find(|b| !b.resolutions.is_empty())
            .expect("spawn body");
        let res = spawn_body.resolutions.values().next().expect("one ref");
        assert!(matches!(res, Resolution::Local(_)));
    }

    #[test]
    fn bare_reference_to_module_fn_from_actor_falls_through_item_scope() {
        // The per-actor scope is only one frame of the lookup chain — a
        // reference that's NOT a per-actor item must still resolve via the
        // module's symbol table.
        let src =
            "mod M\nfn helper() -> Unit {}\nactor A { fn spawn() -> Unit { helper() } test {} }\n";
        let (out, _) = resolve(src);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        let spawn_body = out
            .bodies
            .iter()
            .find(|b| !b.resolutions.is_empty())
            .expect("spawn body");
        let res = spawn_body.resolutions.values().next().expect("one ref");
        assert!(
            matches!(res, Resolution::Item(ItemRef::Fn(_))),
            "`helper` resolves to the module-level fn, got {res:?}"
        );
    }
}
