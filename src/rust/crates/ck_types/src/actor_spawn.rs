//! Typing `<Actor>::spawn(args)` — the actor spawn expression's synthesis arm.
//!
//! `spawn` is not a trait method and not a free function: it is the actor
//! model's one built-in *construction* call site — "the source-level call site
//! is `<Actor>::spawn(args)`" ([actors.md · spawn](../../../../docs/actors.md#spawn)).
//! The body walker ([`crate::check`]) diverts here for every
//! [`ExprKind::Spawn`](ck_hir::ExprKind::Spawn) node.
//!
//! The spawn expression is the **producer** of a [`Ty::Actor`] — the mirror of
//! the `.send` arm, which *consumes* one. The target actor path is
//! **manifest-read** off the CST (the discipline the turbofish / type-test
//! readers use), looked up in module scope, and lifted to
//! `Ty::Actor(ActorTarget::Declared(id))` — the exact lift a `w: World`
//! annotation takes at [`crate::lift`]. A target that is not a declared actor
//! is **E0738**. The arguments are checked against the target's `spawn` slot
//! parameters (from the [`SpawnSigTable`](crate::SpawnSigTable)) through the
//! same call-arg machinery ordinary calls use — arity is **E0701**, a
//! per-argument type mismatch is **E0702**.
//!
//! Synthesis-only, manifest-only (plan.md §5): the `Actor<T>` comes from the
//! manifest actor declaration; nothing is inferred. Typing a spawn does **not**
//! make it run — bringing the instance to life is the next slice, so a spawn
//! reaching the lowering pass is the honest `SpawnUnsupported` error.

use ck_hir::{ActorId, ExprId, ItemRef};
use ck_span::Span;
use ck_syntax::{PathExpr, SpawnExpr, SyntaxKind, SyntaxNode};

use crate::check::Walker;
use crate::diag::{e0701, e0738};
use crate::value_turbofish::find_node_with_span;
use crate::{ActorTarget, Ty};

/// Type one `<Actor>::spawn(args)` expression. Reads the target actor path off
/// the CST, lifts a declared-actor target to
/// [`Ty::Actor(Declared)`](ActorTarget::Declared) and checks the arguments
/// against its `spawn` slot; a non-actor (or unknown) target is **E0738** and
/// the expression fail-softs to [`Ty::Unknown`]. Every argument is synthesized
/// on every path (side-table totality). A free function over `&mut Walker` so
/// the body-walker file stays under the R3 cap — the [`crate::actor_send`]
/// precedent.
pub(crate) fn synth_actor_spawn(cx: &mut Walker<'_>, spawn_span: Span, args: &[ExprId]) -> Ty {
    let Some((name, target_span)) = read_target(cx.body_cst, spawn_span, cx.src) else {
        // A malformed spawn (parser-recovered, already diagnosed) has no
        // readable target: synth every argument for totality, then fail soft.
        synth_all(cx, args);
        return Ty::Unknown;
    };
    let sym = cx.interner.intern(&name);
    let item = cx.scope.lookup(sym).map(|entry| entry.item);
    match item {
        Some(ItemRef::Actor(actor_id)) => {
            check_spawn_args(cx, actor_id, spawn_span, args);
            Ty::Actor(ActorTarget::Declared(actor_id))
        }
        other => {
            // A declared-but-non-actor type gets a "declared here" secondary;
            // an unknown / non-type head has none. `Int::spawn()` and
            // `Widget::spawn()` (a `record`) both land here — only a declared
            // `actor` can be brought to life.
            let decl = match other {
                Some(ItemRef::Type(id)) => Some(cx.interner.type_data(id).span),
                _ => None,
            };
            cx.diagnostics.push(e0738(&name, target_span, decl));
            synth_all(cx, args);
            Ty::Unknown
        }
    }
}

/// Check a spawn call's arguments against the target actor's `spawn` slot
/// parameters. Arity mismatch is **E0701** (anchored at the slot declaration);
/// a per-argument type mismatch flows through the shared
/// [`check_arg_assignability`](crate::method_call::check_arg_assignability)
/// (**E0702**), the very path ordinary calls and method-call sugar take. Every
/// argument is synthesized regardless (side-table totality). An actor with no
/// `spawn` slot is treated as taking zero arguments, anchored at its
/// declaration.
fn check_spawn_args(cx: &mut Walker<'_>, actor_id: ActorId, spawn_span: Span, args: &[ExprId]) {
    let (params, decl_span) = match cx.spawn_sigs.get(actor_id) {
        Some(sig) => (sig.params.clone(), sig.decl_span),
        None => (Vec::new(), cx.interner.actor_data(actor_id).span),
    };
    if args.len() != params.len() {
        cx.diagnostics
            .push(e0701(params.len(), args.len(), spawn_span, decl_span));
        synth_all(cx, args);
        return;
    }
    crate::method_call::check_arg_assignability(cx, args, &params, decl_span);
}

/// Synthesize every argument for side-table totality without checking it — the
/// non-resolved paths (malformed / non-actor target / arity mismatch), whose
/// diagnostic already fired.
fn synth_all(cx: &mut Walker<'_>, args: &[ExprId]) {
    for arg in args {
        cx.synth(*arg);
    }
}

/// Read a spawn expression's target actor path off the body CST: the head
/// segment's text and the target path's span (the **E0738** primary). Mirrors
/// the value-turbofish manifest-read discipline — the HIR
/// [`ExprKind::Spawn`](ck_hir::ExprKind::Spawn) carries only the arguments, so
/// the target is re-read here. `None` for a malformed spawn the parser already
/// diagnosed.
fn read_target(
    body_cst: Option<&SyntaxNode>,
    spawn_span: Span,
    src: &str,
) -> Option<(String, Span)> {
    let root = body_cst?;
    let spawn_node = find_node_with_span(root, spawn_span, SyntaxKind::SpawnExpr)?;
    let target = SpawnExpr::from_node(spawn_node)?.target()?;
    let head = PathExpr::from_node(target)?.head()?;
    Some((head.text(src).to_owned(), target.span))
}
