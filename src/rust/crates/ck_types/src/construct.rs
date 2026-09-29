//! Construction & projection typing — `TY6`'s core.
//!
//! The body walker ([`crate::check`]) hands a [`ExprKind::Record`] or
//! [`ExprKind::With`] node here; this module types the construction surface and
//! emits its diagnostics. Three things land
//! (`docs/impl/type-system/TY6-construction-and-projection.md`):
//!
//! - **record literal** `R { f: v, … }` — completeness (**E0716**, one event per
//!   missing field), unknown field (**E0718**), value mismatch (**E0702**, the
//!   reused boundary-assertion code);
//! - **`with`-override** `r with { f: v }` — the brace is the anonymous-record
//!   check-only form, checked field-by-field against `r`'s record type; no
//!   completeness (the base value supplies the rest);
//! - **`with`-projection** `Q {…} with src` — the one place CkLang copies fields
//!   *across* two record shapes despite [no width subtyping](crate::assignable).
//!   A source field absent on the target is **E0717**; an incompatible same-named
//!   field is **E0702**.
//!
//! The **anonymous record** brace `{ … }` has no [`Ty`] of its own: it is only
//! valid as a `with` operand (where it is checked directly against the target)
//! and otherwise fails with **E0718**'s sibling **E0726** in
//! [`synth_record`]. Free functions over `&mut Walker` (not `Walker` methods) so
//! the body-walker file stays under the R3 per-file cap, mirroring
//! [`crate::method_call`].

use ck_hir::{ExprId, ExprKind, FieldId, FieldInit, ItemRef, Resolution, Symbol, TypeId};
use ck_span::Span;
use ck_syntax::{RecordExpr, SyntaxKind, SyntaxNode, child_nodes};

use crate::check::Walker;
use crate::diag::{e0702, e0706, e0708, e0716, e0717, e0718, e0726, e0746};
use crate::field_access::{field_type_of_id, record_field_id};
use crate::lift::lift_generic_args;
use crate::value_turbofish::find_node_with_span;
use crate::{Ty, assignable};

/// Type a record-construction node reached in a **synthesis** position. A head
/// that resolves to a record type runs the completeness + per-field checks and
/// types as that nominal; the anonymous brace (`ty == None`) is an escaping
/// anonymous record (**E0726**); an unresolved / non-type head fail-softs. The
/// `with`-operand brace / shell forms never reach here — [`synth_with`] handles
/// them directly.
pub(crate) fn synth_record(
    cx: &mut Walker<'_>,
    ty: Option<Resolution>,
    fields: &[FieldInit],
    span: Span,
) -> Ty {
    let Some(type_id) = ty.and_then(type_id_of) else {
        // `ty == None` is the anonymous brace escaping its `with`; a head that
        // resolved to a non-type was already diagnosed by the resolver. Either
        // way, synth the field values for totality and fail soft.
        if ty.is_none() {
            cx.diagnostics.push(e0726(span));
        }
        synth_field_values(cx, fields);
        return Ty::Unknown;
    };
    let supplied = check_supplied_fields(cx, type_id, fields);
    check_completeness(cx, type_id, &supplied, span);
    // A pin failure is already diagnosed (E0706 / E0708); fail soft so the
    // absorbing-`Unknown` rule suppresses the derived E0722 at the use site.
    let Some(args) = pin_literal_args(cx, type_id, span) else {
        return Ty::Unknown;
    };
    Ty::nominal(type_id, args)
}

/// The type arguments of a record literal's nominal — the **value-position**
/// half of the universal-pin law, and the exact analogue of
/// [`crate::variant_ctor`]'s `pin_parent_args` for the `data` side.
///
/// A monomorphic record needs none (`Some(vec![])`, what every literal produced
/// before generic records were constructible). A **generic** record is pinned by
/// its head path's turbofish — `Actor::ActorRef::<Counter> { id: ckid }` — read
/// through the SAME [`lift_generic_args`] that lifts the type-position spelling
/// `ActorRef<Counter>`, so the two spellings produce the identical [`Ty`] by
/// construction and neither side re-derives the argument grammar (a value
/// argument like the `12` in `Tape<Int, 12>` therefore lifts here too).
///
/// The enclosing fn's declared return never contributes. The field values do
/// not pin yet either: R11 (`redesign_lists.md`) makes them arguments, as a
/// call's arguments and a variant's payload are since G8, and the literal's
/// share is recorded under G3. `ActorRef<T>` is *phantom* in `T` — its one field
/// is an `ActorId` — so no field could pin it even in principle. An unpinned
/// parameter is **E0706**, a wrong-arity turbofish **E0708**; both return
/// `None`.
fn pin_literal_args(cx: &mut Walker<'_>, type_id: TypeId, span: Span) -> Option<Vec<Ty>> {
    let param_count = cx.interner.generic_params(type_id).len();
    let decl_span = cx.interner.type_data(type_id).span;
    let Some(args_node) = literal_turbofish_args(cx.body_cst, span) else {
        if param_count == 0 {
            return Some(Vec::new());
        }
        // No pin on a generic record. `GenericParamDecl` carries no span of its
        // own, so the secondary anchors on the record declaration — the same
        // anchoring the variant-constructor pin uses.
        let name = type_name(cx, type_id);
        let param_names: Vec<String> = cx
            .interner
            .generic_params(type_id)
            .iter()
            .map(|p| cx.interner.resolve(p.name).to_owned())
            .collect();
        for param in param_names {
            cx.diagnostics.push(e0706(&param, &name, span, decl_span));
        }
        return None;
    };
    let turbofish_span = args_node.span;
    let args = lift_generic_args(
        args_node,
        type_id,
        cx.src,
        cx.scope,
        cx.interner,
        cx.caller_generics,
    );
    if args.len() != param_count {
        let name = type_name(cx, type_id);
        let diag = e0708(&name, param_count, args.len(), turbofish_span, decl_span);
        cx.diagnostics.push(diag);
        return None;
    }
    Some(args)
}

/// The `GenericArgs` node of the turbofish on a record literal's head path —
/// the `<Counter>` of `Actor::ActorRef::<Counter> { … }`.
///
/// The head is a `PathExpr` and the turbofish rides on it, which is why this is
/// the same lookup [`crate::value_turbofish::find_variant_turbofish`] performs:
/// one shape, "the head path's `::<…>`". The headless `{}::<T>` empty-literal
/// form parks its turbofish on the `RecordExpr` itself and never reaches here —
/// it has no head type to pin.
fn literal_turbofish_args(body_cst: Option<&SyntaxNode>, span: Span) -> Option<&SyntaxNode> {
    let record = find_node_with_span(body_cst?, span, SyntaxKind::RecordExpr)?;
    let head = RecordExpr::from_node(record)?.head()?;
    let turbofish = child_nodes(head).find(|n| n.kind == SyntaxKind::Turbofish)?;
    child_nodes(turbofish).find(|n| n.kind == SyntaxKind::GenericArgs)
}

/// Type a `base with value` node, routing by operand shape: a head-`Record`
/// base is a projection target `Q {…}`; a headless-`Record` value is the
/// override / anonymous-projection brace; everything else is an ordinary value.
/// The four forms and their result types follow the
/// records.md projection table.
pub(crate) fn synth_with(cx: &mut Walker<'_>, base: ExprId, value: ExprId, span: Span) -> Ty {
    // Operand shapes are read off the body arena (lifetime independent of the
    // `&mut cx` borrow), so the slices outlive the synth/diagnostic calls below.
    let base_target = head_record(cx, base);
    let value_brace = headless_record(cx, value);

    if let Some((type_id, base_fields)) = base_target {
        // Projection. The `Q {…}` shell was not synthed (that would fire a
        // spurious completeness check); record its nominal type directly and
        // check the fields the shell *does* supply.
        cx.record_type(base, Ty::nominal(type_id, Vec::new()));
        let mut supplied = check_supplied_fields(cx, type_id, base_fields);
        if let Some(brace) = value_brace {
            // `Q {…} with { … }` — anonymous-source projection: an explicit
            // enumeration, so completeness spans (shell ∪ brace).
            cx.record_type(value, Ty::nominal(type_id, Vec::new()));
            supplied.extend(check_supplied_fields(cx, type_id, brace));
            check_completeness(cx, type_id, &supplied, span);
        } else {
            // `Q {…} with v` — value-source projection: every unsupplied target
            // field must be contributed by the source record.
            let src_ty = cx.synth(value);
            check_projection_source(cx, type_id, &supplied, &src_ty, span);
        }
        return Ty::nominal(type_id, Vec::new());
    }

    // Override: `base` is a value, the result keeps its type.
    let base_ty = cx.synth(base);
    if let Some(brace) = value_brace {
        if let Ty::Nominal { id, .. } = &base_ty {
            // The brace is checked field-by-field against the base record; no
            // completeness (unspecified fields keep their value from `base`).
            let id = *id;
            cx.record_type(value, base_ty.clone());
            check_supplied_fields(cx, id, brace);
        } else {
            // A non-record base already had its error reported (or is Unknown);
            // record the brace node and synth its values for totality.
            cx.record_type(value, Ty::Unknown);
            synth_field_values(cx, brace);
        }
    } else {
        // `r with v` with neither operand a brace — not a documented form; synth
        // the source for totality and keep the base type.
        cx.synth(value);
    }
    base_ty
}

/// Type a `target with mut value` node (MA3c-2a — the in-place form of the
/// single mutation operator, `docs/syntax.md` · "Mutation"). Synthesis-only:
/// the target's synthesized type (an actor state field reads as its DECLARED
/// type) is the manifest surface the value checks against —
///
/// - the bare-expression form (`count with mut count + 1`) asserts
///   `assignable(value, target)` and reuses **E0702** on a mismatch (the same
///   boundary-assertion code record-field values reuse);
/// - the brace-patch form (`buf with mut { len: … }`) checks the named fields
///   against the target's record type, exactly the `with`-override walk (no
///   completeness — unpatched fields keep their value).
///
/// The result is always `Unit`: `with mut` mutates, it does not produce a
/// value. The target's root must be a mutable binding, a `let mut` local or
/// the actor receiver; any other root is E0746, checked here and not left to
/// lowering.
pub(crate) fn synth_with_mut(cx: &mut Walker<'_>, target: ExprId, value: ExprId) -> Ty {
    // The declared-mut discipline: a `with mut` writes through a place path,
    // and the path's ROOT must be a mutable binding — a `let mut` local or the
    // actor receiver, the members of `mut_locals` (ruling R16,
    // `redesign_lists.md`). `x with mut …`, `x.f with mut …` and
    // `x[i].f with mut …` over a plain `let` or a parameter `x` are all
    // **E0746**, named at the root. A path rooted at no binding (a call's
    // result) falls through to the lowering's honest `WithMutTarget`.
    let root = place_root(cx, target);
    if let ExprKind::Ref(Resolution::Local(local)) = cx.body.expr(root).kind
        && !cx.results.mut_locals.contains(&local)
    {
        let span = cx.body.expr(root).span;
        let name = cx
            .src
            .get(span.start.0 as usize..span.end.0 as usize)
            .unwrap_or_default()
            .trim();
        cx.diagnostics.push(e0746(name, span));
    }
    let target_ty = cx.synth(target);
    if let Some(brace) = headless_record(cx, value) {
        if let Ty::Nominal { id, .. } = &target_ty {
            let id = *id;
            cx.record_type(value, target_ty);
            check_supplied_fields(cx, id, brace);
        } else {
            cx.record_type(value, Ty::Unknown);
            synth_field_values(cx, brace);
        }
        return Ty::Unit;
    }
    let value_ty = cx.synth(value);
    if !assignable(&value_ty, &target_ty) {
        let value_span = cx.body.expr(value).span;
        let target_span = cx.body.expr(target).span;
        cx.diagnostics.push(e0702(
            &value_ty,
            &target_ty,
            value_span,
            target_span,
            cx.interner,
        ));
    }
    Ty::Unit
}

/// The expression a place path is rooted at: `x` for `x`, `x.f`, `x[i]` and
/// any chain of field and index steps below it.
fn place_root(cx: &Walker<'_>, mut path: ExprId) -> ExprId {
    loop {
        match cx.body.expr(path).kind {
            ExprKind::FieldAccess { receiver, .. } | ExprKind::Index { receiver, .. } => {
                path = receiver;
            }
            _ => return path,
        }
    }
}

/// The [`TypeId`] a record-literal head resolves to: a nominal record
/// (`ItemRef::Type`) or a `data` variant's own record (`Resolution::Variant`).
/// Other resolutions name no constructible record.
fn type_id_of(res: Resolution) -> Option<TypeId> {
    match res {
        Resolution::Item(ItemRef::Type(id)) | Resolution::Variant(id) => Some(id),
        _ => None,
    }
}

/// `Some((type_id, fields))` when `id` is a head [`ExprKind::Record`] whose head
/// resolves to a record type — the projection-target shell. The returned slice
/// has the body arena's lifetime, independent of any `&mut Walker` borrow.
fn head_record<'a>(cx: &Walker<'a>, id: ExprId) -> Option<(TypeId, &'a [FieldInit])> {
    match &cx.body.expr(id).kind {
        ExprKind::Record {
            ty: Some(res),
            fields,
        } => type_id_of(*res).map(|tid| (tid, fields.as_slice())),
        _ => None,
    }
}

/// `Some(fields)` when `id` is a headless [`ExprKind::Record`] — the anonymous
/// brace on the right of a `with`.
fn headless_record<'a>(cx: &Walker<'a>, id: ExprId) -> Option<&'a [FieldInit]> {
    match &cx.body.expr(id).kind {
        ExprKind::Record { ty: None, fields } => Some(fields.as_slice()),
        _ => None,
    }
}

/// Synth every field value (for side-table totality) without checking — the
/// fail-soft path when the construction target is unknown.
fn synth_field_values(cx: &mut Walker<'_>, fields: &[FieldInit]) {
    for f in fields {
        cx.synth(f.value);
    }
}

/// Check each supplied field against record `type_id`: synth its value, resolve
/// the field name (own field, then a composed trait's), assert the value is
/// assignable to the field type (**E0702**), or report an unknown field name
/// (**E0718**). Returns the supplied field names, in order, for the caller's
/// completeness check.
fn check_supplied_fields(
    cx: &mut Walker<'_>,
    type_id: TypeId,
    fields: &[FieldInit],
) -> Vec<Symbol> {
    let mut supplied = Vec::with_capacity(fields.len());
    for f in fields {
        let fid = record_field_id(type_id, f.name, cx.scope, cx.interner);
        // A field is a typed slot: the empty former `[]` there resolves to the
        // field's type exactly as a `let` annotation resolves it
        // (`plan_values_02.md` §2a) — it has no self-type of its own to keep.
        let value_ty = match fid {
            Some(fid) if crate::check_block::empty_list_former(cx.body.expr(f.value)) => {
                let field_ty = field_type_of_id(fid, cx.field_types);
                cx.record_type(f.value, field_ty.clone());
                field_ty
            }
            _ => cx.synth(f.value),
        };
        if let Some(fid) = fid {
            let field_ty = field_type_of_id(fid, cx.field_types);
            if !assignable(&value_ty, &field_ty) {
                let decl_span = cx.interner.field_data(fid).span;
                let value_span = cx.body.expr(f.value).span;
                cx.diagnostics.push(e0702(
                    &value_ty,
                    &field_ty,
                    value_span,
                    decl_span,
                    cx.interner,
                ));
            }
        } else {
            let name = cx.interner.resolve(f.name).to_owned();
            let recv_ty = Ty::nominal(type_id, Vec::new());
            cx.diagnostics
                .push(e0718(&name, &recv_ty, f.name_span, cx.interner));
        }
        supplied.push(f.name);
    }
    supplied
}

/// **E0716** — every own field of `type_id` not present in `supplied` **and**
/// without a declared `= default`. One event per missing field, primary on the
/// literal `span`, secondary on the field's declaration. A defaulted field
/// omitted from the literal is filled from its default (the default expression
/// is type-checked separately, against the field type — see
/// [`crate::field_defaults`]), so it is not reported missing.
fn check_completeness(cx: &mut Walker<'_>, type_id: TypeId, supplied: &[Symbol], span: Span) {
    let record_name = type_name(cx, type_id);
    let field_ids: Vec<FieldId> = cx.interner.record_fields(type_id).to_vec();
    for fid in field_ids {
        let (fname, decl_span, has_default) = {
            let fd = cx.interner.field_data(fid);
            (fd.name, fd.span, fd.has_default)
        };
        if !has_default && !supplied.contains(&fname) {
            let missing = cx.interner.resolve(fname).to_owned();
            cx.diagnostics
                .push(e0716(&record_name, &missing, span, decl_span));
        }
    }
}

/// The projection field-by-field walk: every target field not supplied by the
/// left shell must be contributed by the source record `src_ty`, with an
/// assignable same-named field. A missing source field is **E0717**; an
/// incompatible same-named field is **E0702**. A non-record source fail-softs
/// (its real error was reported upstream).
fn check_projection_source(
    cx: &mut Walker<'_>,
    type_id: TypeId,
    supplied: &[Symbol],
    src_ty: &Ty,
    span: Span,
) {
    let Ty::Nominal { id: src_id, .. } = src_ty else {
        return;
    };
    let src_id = *src_id;
    let target_name = type_name(cx, type_id);
    let source_name = type_name(cx, src_id);
    let field_ids: Vec<FieldId> = cx.interner.record_fields(type_id).to_vec();
    for fid in field_ids {
        let (fname, target_decl_span) = {
            let fd = cx.interner.field_data(fid);
            (fd.name, fd.span)
        };
        if supplied.contains(&fname) {
            continue;
        }
        let target_field_ty = field_type_of_id(fid, cx.field_types);
        if let Some(sfid) = record_field_id(src_id, fname, cx.scope, cx.interner) {
            let src_field_ty = field_type_of_id(sfid, cx.field_types);
            if !assignable(&src_field_ty, &target_field_ty) {
                cx.diagnostics.push(e0702(
                    &src_field_ty,
                    &target_field_ty,
                    span,
                    target_decl_span,
                    cx.interner,
                ));
            }
        } else {
            let missing = cx.interner.resolve(fname).to_owned();
            cx.diagnostics.push(e0717(
                &target_name,
                &source_name,
                &missing,
                span,
                target_decl_span,
            ));
        }
    }
}

/// The source-text name of a record `type_id`, for the diagnostic templates.
fn type_name(cx: &Walker<'_>, type_id: TypeId) -> String {
    cx.interner
        .resolve(cx.interner.type_data(type_id).name)
        .to_owned()
}
