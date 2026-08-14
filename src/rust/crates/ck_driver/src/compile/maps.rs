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
//! [`build_actor_provides`] joins the fourth: the §2a desugar's
//! `actor X provides E` rows, lifted from byte ranges to real spans.

use std::collections::BTreeSet;
use std::sync::Arc;

use ck_codegen::{AssertOps, IntrinsicReshape, IntrinsicTargets, VariantTags};
use ck_hir::{Interner, ItemRef, ModuleScope, Symbol, TypeId};
use ck_load::LoadedProject;
use ck_lower::layout::{Crossing, FieldSlot, RecordLayout, RecordLayouts, ValueRepr, WORD_BYTES};
use ck_lower::{PayloadSlot, VariantFacts, VariantLayout};
use ck_resolve::LinkedProject;
use ck_resolve::{ActorProviderRow, ModuleSource, ProjectEffectTable, ProviderSource};
use ck_span::{BytePos, Span};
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

/// The §2a desugar's `actor X provides E` rows for every page of the closure,
/// in `module_files()` order, lifted to real [`Span`]s.
///
/// The desugar records each row as a byte range because it has no [`FileId`];
/// only the loader knows which file a page became, so the join happens here —
/// the same shape every other driver-settled table takes. Returned as one
/// `Vec` per page (rather than flattened) because
/// `ck_resolve::ProviderSource` borrows a slice per page, and the provider
/// pass walks pages, not rows.
///
/// The span anchors the generated `record <actor>` name, which is in DESUGARED
/// coordinates — the coordinate system the provider table's diagnostics render
/// in (see `ck_load::desugar::ActorProvides`).
#[must_use]
pub(crate) fn build_actor_provides(loaded: &LoadedProject) -> Vec<Vec<ActorProviderRow>> {
    loaded
        .module_files()
        .map(|f| {
            f.actor_provides
                .iter()
                .map(|p| {
                    let lo = u32::try_from(p.record_span.0).unwrap_or(u32::MAX);
                    let hi = u32::try_from(p.record_span.1).unwrap_or(u32::MAX);
                    ActorProviderRow {
                        effect: p.effect.clone(),
                        span: Span::new(f.file, BytePos(lo), BytePos(hi)),
                        receiver_ops: p
                            .receiver_ops
                            .iter()
                            .map(|r| (r.op.clone(), r.forwarder.clone()))
                            .collect(),
                    }
                })
                .collect()
        })
        .collect()
}

/// The interface operations whose provider `fn` is an instance FORWARDER
/// (owner ruling #37(b)) — the set the lowering threads the caller's receiver
/// into, and the one the call-site gate refuses without one.
///
/// Read off the built provider table rather than off the desugar's rows,
/// because "which fn services this op" is the table's decision: an effect with
/// two providers resolves by config, and only the entry that WON says whether
/// what it won with is a forwarder.
#[must_use]
pub(crate) fn cell_ops(
    providers: &ck_resolve::ProviderTable,
    effects: &ProjectEffectTable,
    interner: &Interner,
) -> std::collections::HashSet<ck_hir::OpId> {
    providers
        .iter()
        .flat_map(|(effect, entries)| {
            entries.iter().flat_map(move |e| {
                e.receiver_ops
                    .iter()
                    .filter_map(move |&n| effects.operation_named(effect, n, interner))
            })
        })
        .collect()
}

/// Locate the closure's compiler-lowered `Assert` operations — **the driver
/// seam for the assert tier** (slice 3a, 2026-08-13).
///
/// `Assert` used to be a Rust built-in: `ck_resolve` allocated its `EffectId`
/// and `OpId`s before any source loaded, so the handles were simply handed
/// over. It is now an ordinary source `effect` in the stdlib's `Assert.ck`, so
/// the compiler has to *find* it — by name, once, here.
///
/// Here is the only place that is allowed. `Assert::check` / `Assert::equal`
/// carry no provider (the `Panic::raise` precedent — they are compiler-lowered
/// by codegen's assert tier, which materializes the predicate's own source
/// text, a thing no CkLang surface can spell), so there is nothing for the
/// ordinary provider tree-search to bind and the tier must recognize the call
/// some other way. It recognizes it by [`ck_hir::OpId`]; this fn is the single
/// hop from spelling to id, and it sits at the **driver** seam — the same
/// idiom as [`super::arena::arena_wiring`] and [`super::testfloor::test_wiring`]. Neither
/// `ck_lower` nor `ck_codegen` ever spells `"Assert"`.
///
/// A closure without `Assert.ck` (a single-file compile, a stdlib-less test
/// harness) yields `None` handles and an unarmed tier: `Assert::*` then fails
/// at name resolution like any other undeclared path, which is the honest
/// answer rather than a built-in that exists whether or not a stdlib does.
///
/// `guard` is deliberately not located: it is declared in `Assert.ck` and has
/// no sink in the tier, so arming it would only move the failure.
pub(crate) fn assert_ops(effects: &ProjectEffectTable, interner: &mut Interner) -> AssertOps {
    let Some(effect) = effects.effect(interner.intern("Assert")) else {
        return AssertOps::default();
    };
    let mut op = |name: &str| {
        let sym = interner.intern(name);
        effects.operation_named(effect, sym, interner)
    };
    AssertOps {
        check: op("check"),
        equal: op("equal"),
        target: None, // only the freestanding test path arms the retarget (FS-test)
    }
}

/// The provider pass's input for the whole closure: each page paired with its
/// `actor … provides …` rows.
///
/// Built here so the CHECK path and the EMIT path feed
/// `ck_resolve::collect_project_providers` from one place. They used to differ
/// by the emit path being the only one that called it at all; now they differ
/// in nothing, which is the point — two callers of one law, never two laws.
///
/// `rows` is [`build_actor_provides`]'s output and must outlive the returned
/// iterator: a `ProviderSource` borrows its slice.
pub(crate) fn provider_sources<'a>(
    loaded: &'a LoadedProject,
    rows: &'a [Vec<ActorProviderRow>],
) -> impl Iterator<Item = ProviderSource<'a>> {
    loaded
        .module_files()
        .zip(rows.iter())
        .map(|(f, actor_provides)| ProviderSource {
            module: ModuleSource {
                tree: &f.tree,
                src: &f.src,
            },
            actor_provides,
        })
}

/// The **compiler-lowered operation set**: every effect operation the compiler
/// implements itself, so provider DI must not look for a provider for it.
///
/// Two effects are in it, and both say so in their own source:
///
/// - **`Assert`** — `check` / `equal` / `guard` are lowered by codegen's assert
///   tier, which materializes the predicate's own source text (nothing in the
///   CkLang surface can spell that).
/// - **`Panic`** — `raise` is the LC10 error-return transform. `Panic.ck`:
///   *"There is no provider: `raise` is compiler-lowered … not dispatched."*
///   Both overloads are included; overloads share a name and get distinct
///   `OpId`s, and every one of them is lowered.
///
/// **Why this exists as a set rather than as `AssertOps`.** The emit path walks
/// Floor IR, by which point LC10 has already rewritten `Panic::raise` into the
/// raise transform — there is no operation reference left to dispatch, so it
/// never needed naming. The CHECK path walks the resolved HIR, where the
/// reference is still there, so the two paths disagree about what they see
/// unless the fact "this op is lowered, not provided" is stated once, here,
/// and handed to both. It is a driver seam like [`assert_ops`]: found by name
/// exactly once, and neither `ck_lower` nor `ck_codegen` spells either name.
#[must_use]
pub(crate) fn compiler_lowered_ops(
    effects: &ProjectEffectTable,
    interner: &mut Interner,
) -> std::collections::HashSet<ck_hir::OpId> {
    let mut lowered = std::collections::HashSet::new();
    for (effect_name, op_name) in [
        ("Assert", "check"),
        ("Assert", "equal"),
        ("Assert", "guard"),
        ("Panic", "raise"),
    ] {
        let Some(effect) = effects.effect(interner.intern(effect_name)) else {
            continue;
        };
        let op = interner.intern(op_name);
        // Every overload, not just the first: `Panic::raise` has two, and a
        // reference to either is a lowered call.
        lowered.extend(
            effects
                .operations(effect)
                .iter()
                .copied()
                .filter(|id| interner.op_data(*id).name == op),
        );
    }
    lowered
}
