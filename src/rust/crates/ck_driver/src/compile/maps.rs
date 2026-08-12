//! The codegen-side **resolution maps** the driver settles off the interner /
//! closure and hands down to `ck_lower` — split out of [`super`] (the compile
//! root) to keep it under the file-LoC cap (R3).
//!
//! `ck_lower` must not depend on `ck_resolve`, so the driver — which holds the
//! resolved bodies, the `= intrinsic` marker, and the interner's `data_info` —
//! builds these tables and passes them in. Codegen / the pass only *read* them;
//! neither re-derives a nominal fact. Three maps live here:
//! [`build_intrinsic_targets`] (which callees are floor intrinsics + their
//! `(module, op)` names), [`build_variant_tags`] (each bare variant's tag), and
//! [`build_variant_facts`] (the **lowering-pass** variant table, built from
//! the HIR *before* the body lowers: arm-head variants, tags, and — LC5 — the
//! per-union tagged-record layouts from the interner + `PayloadTypeTable`).

use std::collections::BTreeSet;
use std::sync::Arc;

use ck_codegen::{IntrinsicReshape, IntrinsicTargets, VariantTags};
use ck_hir::{Interner, ItemRef, ModuleScope, Symbol, TypeId};
use ck_load::LoadedProject;
use ck_lower::layout::{Crossing, FieldSlot, RecordLayout, RecordLayouts, ValueRepr, WORD_BYTES};
use ck_lower::{PayloadSlot, VariantFacts, VariantLayout};
use ck_resolve::LinkedProject;
use ck_syntax::{DeclHead, MemberExpr, SyntaxNode, child_nodes};
use ck_types::{FieldTypeTable, PayloadTypeTable, Ty};

/// Build the codegen-side intrinsic table over the whole closure: every
/// top-level `= intrinsic`-bodied `fn`, keyed by its resolved [`ck_hir::FnId`] to
/// its `(module, op)` qualified name. Codegen maps that pair to the floor symbol,
/// so a call's intrinsic-ness comes from the callee fn's registered identity, not
/// from the call site's text. Mirrors the resolver's `collect_unknown_intrinsics`
/// scan, but records the target context instead of checking membership.
pub(super) fn build_intrinsic_targets(
    loaded: &LoadedProject,
    linked: &LinkedProject,
    interner: &mut Interner,
) -> IntrinsicTargets {
    let mut targets = IntrinsicTargets::new();
    for f in loaded.module_files() {
        let Some(module_id) = f
            .module_name()
            .and_then(|name| linked.modules.module(interner.intern(name)))
        else {
            continue;
        };
        let Some(scope) = linked.modules.scope(module_id) else {
            continue;
        };
        let Some(module_name) = f.module_name() else {
            continue;
        };
        for node in child_nodes(&f.tree) {
            let Some(DeclHead::Fn(fdecl)) = DeclHead::from_node(node) else {
                continue;
            };
            if !fdecl.is_intrinsic() {
                continue;
            }
            let Some(name) = fdecl.name().map(|n| n.text(&f.src)) else {
                continue;
            };
            // The lowering target codegen keys off is the BODY OPCODE
            // (`= intrinsic.<opcode>`), read verbatim off the source — the
            // format-driven emitter selects its Cranelift strategy from it. A
            // bare `= intrinsic` body carries no opcode; its fn NAME is the key
            // — legal only for the condemned-compound allow-list (the Memory
            // rump, Supervisor/Scheduler/Test special forms, the Bytes pair),
            // each entry owned by the slice that re-expresses it as CkLang.
            let op = fdecl
                .intrinsic_opcode_span()
                .map_or(name, |s| &f.src[s.start.to_usize()..s.end.to_usize()]);
            if let Some(ItemRef::Fn(fn_id)) = scope.lookup(interner.intern(name)).map(|e| e.item) {
                targets.insert(fn_id, module_name.to_owned(), op.to_owned());
            }
        }
    }
    targets
}

/// Build the codegen-side **intrinsic-body operand reshape** map (parallel to
/// [`build_intrinsic_targets`]): for each floor `= intrinsic.<op>(operands)` fn
/// whose body applies a record projection to one of its operands, the per-operand
/// plan codegen replays at the call site. `Floor::address_at(base: Region, offset:
/// usize) = intrinsic.iadd(base.offset, offset)` yields `[Some(offset), None]` —
/// operand 0 projects the `offset` field of param `base`, operand 1 passes through.
///
/// An intrinsic body emits exactly one op on materialized operands; materializing
/// is ordinary expression evaluation through the one generic value law, record
/// projections included. So the driver reads each operand expression off the body
/// CST: a `receiver.field` [`MemberExpr`] contributes `Some(field)`, anything else
/// (a bare positional param) `None`. A fn with no projecting operand contributes
/// no row (all pass-through — the 1:1 leaves), so the map stays tiny. Keyed by the
/// resolved [`ck_hir::FnId`], like the intrinsic table; the driver settles it
/// (`ck_lower` must not depend on `ck_resolve`) and codegen only reads it.
pub(super) fn build_intrinsic_reshape(
    loaded: &LoadedProject,
    linked: &LinkedProject,
    interner: &mut Interner,
) -> IntrinsicReshape {
    let mut reshape = IntrinsicReshape::new();
    for f in loaded.module_files() {
        let Some(module_id) = f
            .module_name()
            .and_then(|name| linked.modules.module(interner.intern(name)))
        else {
            continue;
        };
        let Some(scope) = linked.modules.scope(module_id) else {
            continue;
        };
        for node in child_nodes(&f.tree) {
            let Some(DeclHead::Fn(fdecl)) = DeclHead::from_node(node) else {
                continue;
            };
            let (Some(name), Some(arg_list)) = (
                fdecl.name().map(|n| n.text(&f.src)),
                fdecl.intrinsic_arg_list(),
            ) else {
                continue;
            };
            // Per operand: a `receiver.field` projection → `Some(field)`; a bare
            // param → `None`. Skip the fn unless at least one operand projects
            // (the all-`None` 1:1 leaves emit over their call args unchanged).
            let plan: Vec<Option<Symbol>> = child_nodes(arg_list)
                .map(|arg| {
                    MemberExpr::from_node(arg)
                        .and_then(|m| m.field_name())
                        .map(|field| interner.intern(field.text(&f.src)))
                })
                .collect();
            if plan.iter().any(Option::is_some)
                && let Some(ItemRef::Fn(fn_id)) =
                    scope.lookup(interner.intern(name)).map(|e| e.item)
            {
                reshape.insert(fn_id, plan);
            }
        }
    }
    reshape
}

/// Build the codegen-side **variant discriminant** map (P2.3) from the interner:
/// each registered bare-variant `data` value's own [`ck_hir::TypeId`] to its
/// integer tag (its 0-based declaration index). N1 collection (`link_project`)
/// already populated the interner's `data_info`, so this is a pure read; the
/// driver settles the tag and hands it down, keeping `ck_lower` free of any
/// nominal-lookup dependency (mirrors [`build_intrinsic_targets`]).
pub(super) fn build_variant_tags(interner: &Interner) -> VariantTags {
    let mut tags = VariantTags::new();
    for (variant, tag) in interner.variant_tags() {
        tags.insert(variant, tag);
    }
    tags
}

/// Build the **variant fact** table ([`ck_lower::VariantFacts`]) over one HIR
/// body, **before** it lowers (LC2/LC5 — the lowering pass consumes it to
/// fold each variant arm into a tag compare and to lay each mixed union's
/// tagged-record frame). Three fact sets, all driver-settled (`ck_lower`
/// stays free of `ck_resolve` / the CST / the interner, mirroring
/// [`build_variant_tags`]):
///
/// - **tags**: every registered variant's P2.3 discriminant.
/// - **mixed-union layouts** ([`insert_mixed_layouts`]): the per-union repr
///   rule + slot offsets, from the interner's `data_info` + the TY7
///   [`PayloadTypeTable`].
/// - **arm heads**: for every variant match-arm pattern (bare AND payload),
///   read + resolve its head path off the module CST at the pattern's span
///   ([`ck_types::read_variant_pattern_head`]) to the variant's own
///   [`TypeId`]. A head that does not resolve contributes nothing (the pass
///   then reports the missing fact honestly).
pub(crate) fn build_variant_facts(
    tree: &SyntaxNode,
    src: &str,
    scope: &ModuleScope,
    hir: &ck_hir::Body,
    interner: &mut Interner,
    payload_types: &PayloadTypeTable,
    field_types: &FieldTypeTable,
) -> VariantFacts {
    let mut facts = VariantFacts::new();
    for (vid, tag) in interner.variant_tags() {
        facts.insert_tag(vid, tag);
    }
    insert_mixed_layouts(interner, payload_types, field_types, &mut facts);
    for expr in hir.iter() {
        let ck_hir::ExprKind::Match { arms, .. } = &expr.kind else {
            continue;
        };
        for arm in arms {
            let ck_hir::PatternKind::Variant { .. } = &arm.pattern.kind else {
                continue;
            };
            let span = arm.pattern.span;
            if let Some(vid) = ck_types::read_variant_pattern_head(tree, span, src, scope, interner)
            {
                facts.insert_arm(span, vid);
            }
        }
    }
    facts
}

/// Record every **mixed** (payload-carrying) union's tagged-record layout into
/// `facts` — the LC5 repr law (`arenas.md`): a union where every variant is
/// payload-free keeps the immediate P2.3 tag word (no entry); a union with ANY
/// payload-carrying variant is a tagged record — word 0 the tag, each
/// variant's positional payloads at contiguous slots after it, union width =
/// tag + max-of-cases — and **every** variant of it gets an entry (the repr is
/// per-union). A union whose frame is not expressible yet — a generic parent
/// (generic-UNION layout instantiation — LC6 stamped generic *fns* only), a
/// named-payload variant (no positional cache), a payload type
/// outside [`payload_repr`]'s law — is marked `None` for every variant, so the
/// pass errors honestly instead of guessing.
fn insert_mixed_layouts(
    interner: &Interner,
    payload_types: &PayloadTypeTable,
    field_types: &FieldTypeTable,
    facts: &mut VariantFacts,
) {
    let parents: BTreeSet<TypeId> = interner
        .variant_tags()
        .filter_map(|(vid, _)| interner.variant_parent(vid))
        .collect();
    for parent in parents {
        let Some(info) = interner.data_info(parent) else {
            continue;
        };
        if info.variants.iter().all(|v| v.payload_arity == 0) {
            continue; // all-bare: the immediate tag-word repr (P2.3), unchanged.
        }
        let layouts = (interner.generic_params(parent).is_empty())
            .then(|| plan_union_slots(info, payload_types, interner, field_types))
            .flatten();
        match layouts {
            Some((per_variant, union_size)) => {
                for (vid, slots) in per_variant {
                    facts.insert_mixed(vid, Some(VariantLayout { union_size, slots }));
                }
            }
            None => {
                for v in &info.variants {
                    facts.insert_mixed(v.type_id, None);
                }
            }
        }
    }
}

/// One planned mixed union: each variant's payload slots plus the union frame
/// size (tag word + max payload bytes).
type UnionPlan = (Vec<(TypeId, Vec<PayloadSlot>)>, u32);

/// Plan one mixed union's per-variant payload slots + the union frame size
/// (tag word + max payload bytes). `None` when any variant's frame is outside
/// the law — the whole union is then inexpressible (its width is max-of-cases,
/// so one unknown case poisons all).
fn plan_union_slots(
    info: &ck_hir::DataInfo,
    payload_types: &PayloadTypeTable,
    interner: &Interner,
    field_types: &FieldTypeTable,
) -> Option<UnionPlan> {
    let mut per_variant = Vec::with_capacity(info.variants.len());
    let mut max_payload: u32 = 0;
    for v in &info.variants {
        if v.payload_arity == 0 {
            per_variant.push((v.type_id, Vec::new()));
            continue;
        }
        // A named-payload variant has no positional cache — inexpressible.
        let payloads = payload_types.instantiate(v.type_id, &[])?;
        let mut slots = Vec::with_capacity(payloads.len());
        let mut cursor = WORD_BYTES;
        for ty in &payloads {
            let repr = payload_repr(ty, interner, field_types)?;
            let width = repr.byte_width();
            slots.push(PayloadSlot {
                offset: cursor,
                repr,
            });
            cursor += width;
        }
        max_payload = max_payload.max(cursor - WORD_BYTES);
        per_variant.push((v.type_id, slots));
    }
    Some((per_variant, WORD_BYTES + max_payload))
}

/// Build the **mixed-union** half of the value-type ABI table (FC-b) — the
/// companion to [`super::record_abi::build_record_layouts`], merged into the
/// same [`RecordLayouts`] the driver threads to the pass + codegen. Every
/// **mixed** (payload-carrying) union crosses a `fn` boundary by value as its
/// tagged-record frame: a word-granular POD of `union_size / 8` words (the tag
/// word, then payload words padded to the widest variant — `arenas.md`
/// max-of-cases; `data` is sugar, so a union frame is itself a record). Each frame is
/// keyed under the union PARENT and every VARIANT [`TypeId`] (a mixed-union
/// value is typed either way), so a caller-side flatten and callee-side repack
/// read one shared layout and agree by construction. An **all-bare** union (no
/// payload) keeps its one P2.3 tag word — no row. A union whose frame is not
/// expressible yet (generic parent, named payload, out-of-law payload) gets no
/// row either; the pass already errors honestly on its use. By `TypeId`, never
/// by name.
pub(crate) fn build_union_layouts(
    interner: &Interner,
    payload_types: &PayloadTypeTable,
    field_types: &FieldTypeTable,
) -> RecordLayouts {
    let mut out = RecordLayouts::new();
    let parents: BTreeSet<TypeId> = interner
        .variant_tags()
        .filter_map(|(vid, _)| interner.variant_parent(vid))
        .collect();
    for parent in parents {
        let Some(info) = interner.data_info(parent) else {
            continue;
        };
        if info.variants.iter().all(|v| v.payload_arity == 0)
            || !interner.generic_params(parent).is_empty()
        {
            continue;
        }
        let Some((_, union_size)) = plan_union_slots(info, payload_types, interner, field_types)
        else {
            continue;
        };
        let layout = Arc::new(union_frame(union_size));
        out.insert(parent, Arc::clone(&layout));
        for v in &info.variants {
            out.insert(v.type_id, Arc::clone(&layout));
        }
    }
    out
}

/// A mixed-union frame's crossing layout: `size / 8` word-granular `Int` slots
/// at ascending word offsets. The frame is word-granular by construction
/// ([`plan_union_slots`] admits only word-multiple payload reprs — `Int` 8,
/// `String` 16, a bare variant 8 — so `size` is always a multiple of
/// [`WORD_BYTES`]), so every crossing word is one plain `i64`: a `String`
/// payload's `(ptr, len)` pair rides as two words, bit-identically. The slot
/// names are never read — a union frame is matched, never projected by field
/// name — so a placeholder [`Symbol`] suffices.
fn union_frame(size: u32) -> RecordLayout {
    let fields = (0..size / WORD_BYTES)
        .map(|k| FieldSlot {
            name: Symbol(0),
            offset: k * WORD_BYTES,
            repr: ValueRepr::Int,
        })
        .collect();
    RecordLayout {
        fields,
        size,
        crossing: Crossing::ByValue,
    }
}

/// The frame representation of one positional payload type — the LC5 slice of
/// the [`ck_lower::layout`] value law a declaration can pin: an `Int` one
/// word, a **`newtype`** its declared flat descriptor (a `String` payload's
/// `(position, len)` pair), an **all-bare** `data` union its one tag word
/// (P2.3 — a bare-variant value embeds like an `Int`). Anything else (a record,
/// a nested mixed union, `Bool`, a generic) is `None` — the union is then
/// honestly inexpressible, never a guessed slot.
fn payload_repr(ty: &Ty, interner: &Interner, field_types: &FieldTypeTable) -> Option<ValueRepr> {
    if ck_types::is_word_int_ty(ty, interner) {
        return Some(ValueRepr::Int);
    }
    // A `newtype`'s declared descriptor, resolved before the bare-`data`-union
    // test (a `newtype` is an ordinary nominal here).
    if let Some(repr @ ValueRepr::Flat(_)) =
        super::record_abi::value_repr_of(interner, field_types, ty)
    {
        return Some(repr);
    }
    match ty {
        Ty::Nominal { id, .. } => interner
            .data_info(*id)
            .is_some_and(|info| {
                !info.variants.is_empty() && info.variants.iter().all(|v| v.payload_arity == 0)
            })
            .then_some(ValueRepr::Variant),
        _ => None,
    }
}
