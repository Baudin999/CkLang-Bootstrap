//! The **type-declaration half** of `ckc sizes`: one node per `record`,
//! `actor`, `data`, `type` alias and `newtype`, each folded through the
//! existing `ck_types::arena_size` laws — no sizing law is defined here.
//!
//! The `actor` arm is the one that looks special and is not: under the §2a
//! desugar an actor **is** a record (`plan_actor_state.md` §3), so its region is
//! the ordinary record fold, run through [`ck_types::arena_size_with_mailbox`]
//! so the state / call-stack / mailbox regions are named exactly as `--mem`
//! names them. The keyword is gone from the desugared page, so the actor set
//! is read off the loader's `actors` list — the same keyword-driven probe
//! `--mem` uses. The mailbox itself (T6) is
//! [`super::super::seat_resolve::actor_mailbox`] — the driver's already-
//! resolved width-seat facts, never re-derived here.

use std::collections::HashMap;

use ck_hir::{Interner, ItemRef, ModuleScope, TypeId};
use ck_load::{LoadedFile, ReceiveTier};
use ck_span::Span;
use ck_syntax::{DeclHead, NameToken, child_nodes};
use ck_types::{
    GenericParam, InternerLayout, Mailbox, Ty, TypeLayout, UnboundedComponent,
    arena_size_with_mailbox, lift_required_type_ref, type_size,
};

use crate::query::{Node, kind};

use super::{FilePlan, bytes_value, size_value, span_in, unbounded_children};

/// What the actor call-stack region reports until `plan_call_stack` composes it
/// — the one region no fold has yet produced a number for. Shared with the
/// `--mem` report (`crate::progress`) so the two surfaces cannot drift into
/// telling different stories about the same missing number (ruling #40).
pub const NOT_COMPOSED: &str = "NOT COMPOSED (→ plan_call_stack)";

/// What a declaration contributes to the fold, reduced to interner-free data
/// during phase A.
pub(super) enum DeclShape {
    /// A `record`: the Σ-of-fields fold, with the field breakdown read off the
    /// layout in phase B.
    Record(TypeId),
    /// An `actor`: the same record, run through
    /// [`arena_size_with_mailbox`] so the regions are named. The mailbox is
    /// resolved once, at plan time (`actor_mailbox`), alongside any
    /// unbounded component it surfaced and the per-`receive` purity tier
    /// (D6/T15) that rides the same rows.
    Actor {
        id: TypeId,
        mailbox: Mailbox,
        mailbox_unbounded: Vec<UnboundedComponent>,
        tiers: Vec<ReceiveTier>,
    },
    /// A `data`: the max(cases) + tag fold over the variant union.
    Data { ty: Ty, cases: Vec<(String, Ty)> },
    /// A `type` alias or a `newtype`: one declared type to fold, plus the
    /// representation the declaration spelled, when it spelled one.
    Alias { ty: Ty, rep: Option<Ty> },
}

/// One planned declaration node.
pub(super) struct DeclPlan {
    kind: &'static str,
    label: String,
    span: ck_span::Span,
    shape: DeclShape,
}

/// Plan every sizable top-level declaration of `f`, in source order.
/// `seat_widths` is the driver's resolved width-seat table
/// (`seat_resolve::resolve_desugar_seats`) — the mailbox fold reads it for
/// any declaration the loader's `actors` list names.
pub(super) fn plan(
    f: &LoadedFile,
    scope: &ModuleScope,
    interner: &mut Interner,
    seat_widths: &HashMap<Span, u32>,
) -> Vec<DeclPlan> {
    let mut out = Vec::new();
    for node in child_nodes(&f.tree) {
        let Some(decl) = DeclHead::from_node(node) else {
            continue;
        };
        let planned = match decl {
            DeclHead::Record(d) => plan_record(f, scope, interner, d.name(), seat_widths),
            DeclHead::Data(d) => plan_data(f, scope, interner, d.name()),
            DeclHead::Newtype(d) => {
                let generics = binders(&d.generic_params(), f, interner);
                let rep = d
                    .alias_target()
                    .map(|t| lift_target(f, scope, interner, &generics, t));
                plan_nominal_alias(f, scope, interner, d.name(), "newtype", rep)
            }
            DeclHead::TypeAlias(d) => plan_type_alias(f, scope, interner, d),
            _ => None,
        };
        out.extend(planned);
    }
    out
}

/// A `record` — or an `actor`, when the loader's keyword-driven `actors` list
/// names this record as one (the §2a desugar replaced the keyword at load).
/// An actor's mailbox is resolved HERE, once, off `f`'s width seats
/// (`seat_resolve::actor_mailbox`) — never re-derived at render time.
fn plan_record(
    f: &LoadedFile,
    scope: &ModuleScope,
    interner: &mut Interner,
    name: Option<NameToken>,
    seat_widths: &HashMap<Span, u32>,
) -> Option<DeclPlan> {
    let (text, id, span) = resolve_type(f, scope, interner, name)?;
    let is_actor = f.actors.iter().any(|a| a == &text);
    Some(DeclPlan {
        kind: if is_actor { kind::ACTOR } else { kind::RECORD },
        label: if is_actor {
            format!("actor {text}")
        } else {
            format!("record {text}")
        },
        span,
        shape: if is_actor {
            let mb = crate::compile::seat_resolve::actor_mailbox(f, seat_widths);
            DeclShape::Actor {
                id,
                mailbox: mb.mailbox,
                mailbox_unbounded: mb.unbounded,
                tiers: mb.tiers,
            }
        } else {
            DeclShape::Record(id)
        },
    })
}

/// A `data`: its cases become a union, which the existing walk sizes as
/// max(cases) + one tag word.
fn plan_data(
    f: &LoadedFile,
    scope: &ModuleScope,
    interner: &mut Interner,
    name: Option<NameToken>,
) -> Option<DeclPlan> {
    let (text, id, span) = resolve_type(f, scope, interner, name)?;
    let variants: Vec<(TypeId, ck_hir::Symbol)> = interner
        .data_info(id)
        .map(|info| info.variants.iter().map(|v| (v.type_id, v.name)).collect())
        .unwrap_or_default();
    let cases: Vec<(String, Ty)> = variants
        .into_iter()
        .map(|(tid, sym)| {
            (
                interner.resolve(sym).to_owned(),
                Ty::nominal(tid, Vec::new()),
            )
        })
        .collect();
    let ty = Ty::union(cases.iter().map(|(_, t)| t.clone()).collect::<Vec<Ty>>());
    Some(DeclPlan {
        kind: kind::DATA,
        label: format!("data {text}"),
        span,
        shape: DeclShape::Data { ty, cases },
    })
}

/// A `newtype`: the declared nominal is the thing that has a size (a scalar
/// leaf reads its repr's width, `String` its two-word handle plus unbounded
/// content, anything else is honestly opaque). Its spelled representation, when
/// present, is reported as a child.
fn plan_nominal_alias(
    f: &LoadedFile,
    scope: &ModuleScope,
    interner: &mut Interner,
    name: Option<NameToken>,
    keyword: &str,
    rep: Option<Ty>,
) -> Option<DeclPlan> {
    let (text, id, span) = resolve_type(f, scope, interner, name)?;
    Some(DeclPlan {
        kind: kind::TYPE,
        label: format!("{keyword} {text}"),
        span,
        shape: DeclShape::Alias {
            ty: Ty::nominal(id, Vec::new()),
            rep,
        },
    })
}

/// A `type` alias is **transparent**: it is its target, so the target is what
/// gets folded. A malformed alias with no target (already diagnosed) is skipped.
fn plan_type_alias(
    f: &LoadedFile,
    scope: &ModuleScope,
    interner: &mut Interner,
    d: ck_syntax::TypeAliasDecl<'_>,
) -> Option<DeclPlan> {
    let name = d.name()?;
    let text = name.text(&f.src).to_owned();
    let generics = binders(&d.generic_params(), f, interner);
    let ty = lift_target(f, scope, interner, &generics, d.target()?);
    Some(DeclPlan {
        kind: kind::TYPE,
        label: format!("type {text}"),
        span: name.span,
        shape: DeclShape::Alias { ty, rep: None },
    })
}

/// Resolve a declaration's name to the `TypeId` it entered module scope under.
fn resolve_type(
    f: &LoadedFile,
    scope: &ModuleScope,
    interner: &mut Interner,
    name: Option<NameToken>,
) -> Option<(String, TypeId, ck_span::Span)> {
    let name = name?;
    let text = name.text(&f.src).to_owned();
    let sym = interner.intern(&text);
    match scope.lookup(sym).map(|e| e.item) {
        Some(ItemRef::Type(id)) => Some((text, id, name.span)),
        _ => None,
    }
}

/// The declaration's generic binders as a lift map, so an occurrence of `T` in
/// its target lifts to a type **variable** (reported "un-instantiated generic
/// parameter") rather than to an unresolved name. Read through
/// [`ck_types::binder_list`] — the one reading of a `<…>` list — so a value
/// binder (`size: Size`) is a value here exactly as it is in a signature, and
/// never a type variable in one pass and a value in the other. The ids are local
/// to this standalone fold; nothing compares them against a signature's.
fn binders(
    params: &[ck_syntax::TypeParam<'_>],
    f: &LoadedFile,
    interner: &mut Interner,
) -> Vec<GenericParam> {
    let mut next_var = 0u32;
    ck_types::binder_list(params.to_vec(), &f.src, interner, &mut next_var)
}

/// Lift a declaration's target type reference under its own binders.
fn lift_target(
    f: &LoadedFile,
    scope: &ModuleScope,
    interner: &mut Interner,
    generics: &[GenericParam],
    target: ck_syntax::TypeRef<'_>,
) -> Ty {
    lift_required_type_ref(target, &f.src, scope, interner, generics)
}

/// Render one planned declaration.
pub(super) fn render(
    plan: &DeclPlan,
    file: &FilePlan<'_>,
    layout: &InternerLayout<'_>,
    interner: &Interner,
) -> Node {
    let mut node = Node::new(plan.kind, plan.label.clone()).with_span(span_in(file, plan.span));
    match &plan.shape {
        DeclShape::Record(id) => render_record(&mut node, *id, layout, interner),
        DeclShape::Actor {
            id,
            mailbox,
            mailbox_unbounded,
            tiers,
        } => render_actor(
            &mut node,
            *id,
            mailbox,
            mailbox_unbounded,
            tiers,
            layout,
            interner,
        ),
        DeclShape::Data { ty, cases } => render_data(&mut node, ty, cases, layout, interner),
        DeclShape::Alias { ty, rep } => render_alias(&mut node, ty, rep.as_ref(), layout, interner),
    }
    node
}

/// A record: the Σ fold, one child per field carrying that field's own
/// contribution, then the unbounded components with their full paths.
fn render_record(node: &mut Node, id: TypeId, layout: &InternerLayout<'_>, interner: &Interner) {
    let size = type_size(&Ty::nominal(id, Vec::new()), layout);
    node.value = Some(size_value(&size));
    push_fields(node, kind::FIELD, id, layout, interner);
    unbounded_children(&size.unbounded, node);
}

/// An actor: the region **is** the record (§2a), so the same fold runs through
/// [`arena_size_with_mailbox`], which names the three regions. The state
/// region's children are the record's fields — the actor's `let mut` bindings
/// plus the three header fields (`id`, `sup`, `tick`) the desugar prepends,
/// which occupy the region too. The mailbox region's children are its per-`receive` terms.
/// `mailbox` was resolved at plan time
/// (`seat_resolve::actor_mailbox`); `mailbox_unbounded` carries any component
/// it could not size (honestly folded into the actor's unbounded list, never
/// dropped) and `tiers` the per-`receive` purity tier, parallel to the terms.
fn render_actor(
    node: &mut Node,
    id: TypeId,
    mailbox: &Mailbox,
    mailbox_unbounded: &[UnboundedComponent],
    tiers: &[ReceiveTier],
    layout: &InternerLayout<'_>,
    interner: &Interner,
) {
    let mut arena =
        arena_size_with_mailbox(&[Ty::nominal(id, Vec::new())], &[], mailbox.clone(), layout);
    arena.unbounded.extend(mailbox_unbounded.iter().cloned());
    node.value = Some(if arena.is_bounded() {
        bytes_value(arena.bounded_bytes())
    } else {
        format!("{} B + unbounded", arena.bounded_bytes())
    });

    let mut state = Node::new(kind::REGION, "state").with_value(bytes_value(arena.state_bytes));
    push_fields(&mut state, kind::STATE, id, layout, interner);
    node.push(state);
    // NOT a number, and deliberately not `0 B` (ruling #40, binding): nothing
    // composes an actor's call-stack region yet — `actor_arena_size` passes an
    // empty frames slice, and the arena-root marker that would let it compose
    // the `spawn`/`receive` chains is flow-of-execution modeling that
    // `plan_call_stack` owns. `0 B` would be a positive claim the compiler did
    // not compute: a false proof in miniature, and #35's law ("never certify
    // what you cannot see") governs a report's claims as much as the door's.
    node.push(Node::new(kind::REGION, "call stack").with_value(NOT_COMPOSED));
    // The mailbox region breaks down per `receive` fn (T9/D1): one term per
    // mailbox, each naming its message, its declared `concurrency N`, the slot
    // width THAT message pays — never the actor's widest — and the handler's
    // derived purity tier (T15/D6, `ck_load::desugar::tier`). The tier is not a
    // byte factor; it is here because this line IS the per-`receive` report, and
    // an AI author verifying what the compiler concluded reads it here.
    let mut mb = Node::new(kind::REGION, "mailbox").with_value(bytes_value(arena.mailbox.bytes()));
    for (i, term) in arena.mailbox.terms.iter().enumerate() {
        let tier = tiers
            .get(i)
            .map_or_else(String::new, |t| format!(" · {}", t.as_str()));
        mb.push(
            Node::new(
                kind::REGION,
                format!(
                    "receive<{msg}> x {n} slots of {w} B{tier}",
                    msg = term.message,
                    n = term.concurrency,
                    w = term.message_size
                ),
            )
            .with_value(bytes_value(term.bytes())),
        );
    }
    node.push(mb);
    unbounded_children(&arena.unbounded, node);
}

/// One child per field of `id`, each sized by the same law as the whole.
fn push_fields(
    node: &mut Node,
    child_kind: &'static str,
    id: TypeId,
    layout: &InternerLayout<'_>,
    interner: &Interner,
) {
    for (name, ty) in layout.record_fields(id) {
        let size = type_size(&ty, layout);
        node.push(
            Node::new(
                child_kind,
                format!("{name}: {}", ck_types::display(&ty, interner)),
            )
            .with_value(size_value(&size)),
        );
    }
}

/// A `data`: the union fold — **max** of the cases plus one tag word, never the
/// sum. Each case child shows its own standalone size (its tag + payload), so
/// the children deliberately do not add up to the parent.
fn render_data(
    node: &mut Node,
    ty: &Ty,
    cases: &[(String, Ty)],
    layout: &InternerLayout<'_>,
    interner: &Interner,
) {
    let size = type_size(ty, layout);
    node.value = Some(size_value(&size));
    node.push(Node::new(
        kind::NOTE,
        "the cases share one region: max(cases) + tag",
    ));
    for (name, case) in cases {
        let case_size = type_size(case, layout);
        node.push(
            Node::new(
                kind::FIELD,
                format!("{name}: {}", ck_types::display(case, interner)),
            )
            .with_value(size_value(&case_size)),
        );
    }
    unbounded_children(&size.unbounded, node);
}

/// A `type` alias or a `newtype`.
fn render_alias(
    node: &mut Node,
    ty: &Ty,
    rep: Option<&Ty>,
    layout: &InternerLayout<'_>,
    interner: &Interner,
) {
    let size = type_size(ty, layout);
    node.value = Some(size_value(&size));
    if let Some(rep) = rep {
        let rep_size = type_size(rep, layout);
        node.push(
            Node::new(
                kind::FIELD,
                format!("= {}", ck_types::display(rep, interner)),
            )
            .with_value(size_value(&rep_size)),
        );
    }
    unbounded_children(&size.unbounded, node);
}
