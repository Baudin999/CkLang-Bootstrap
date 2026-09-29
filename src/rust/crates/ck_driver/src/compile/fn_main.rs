//! The `fn main` run-entry emit, split out of [`super`] (the compile root) to
//! keep it under the file-LoC cap (R3).
//!
//! Since FS8 there is ONE entry shape: `main`'s Floor IR, its compile-time
//! dispatch, and all its user fns (same-module callees + the dispatched CkLang
//! providers like `StdoutLog::info`) are built once and handed to the
//! freestanding `ck_entry` emit. A body reaching a leaf with no freestanding
//! lowering is an honest codegen error — the pre-FS8 libc + `ck_rt` fallback
//! link died with the `ck_rt` crate.

use std::collections::HashMap;
use std::path::Path;

use ck_codegen::{MemTypes, OpDispatch, UserFn, VariantTags};
use ck_diag::Diagnostic;
use ck_hir::{FnId, Interner, ItemRef, ModuleScope, TypeId};
use ck_load::{LoadedFile, LoadedProject};
use ck_lower::floor_ir::{self, ExprKind};
use ck_lower::layout::ValueRepr;
use ck_resolve::{ResolvedModule, lower_body_typed, resolve_module_bodies};
use ck_span::Span;
use ck_types::{FieldTypeTable, Ty};

use crate::config::EnvConfig;
use crate::user_fns::LoweredUserFn;

use super::cross_module::lower_cross_module_fns;
use super::maps::build_variant_facts;
use super::{
    ClosureAnalysis, CompileError, SeamFacts, Tables, build_variant_tags, find_fn, typecheck,
    user_fn_refs,
};

/// Try to emit `f`'s fn `name` (if it declares one) as the run entry: the
/// program's entry fn, or a shell's `fn main`. `Ok(None)` means this file has
/// no such fn; `Ok(Some(program))` is the emitted object
/// plus the per-fn frame reconciliation measured while emitting it
/// ([`super::frames`]); `Err` is a real failure (an un-bodied `main`, a
/// resolution error, a codegen error).
///
/// Resolves `main`'s body to Floor IR, discovers its same-module user-fn callees,
/// binds compile-time dispatch (each interface op → its provider `fn`), lowers the
/// dispatched CkLang provider fns cross-module (FS3), then delegates the link-mode
/// choice + emit to [`emit_by_link_mode`].
#[allow(clippy::too_many_arguments)] // the FS3 entry-emit context plus the slice-8d·i·b exotic-literal fold map, threaded to `main`'s body lowering.
pub(super) fn try_emit_fn_main<'a>(
    (f, name): (&'a LoadedFile, &str),
    unit: (&'a LoadedProject, &Path),
    analysis: &'a ClosureAnalysis,
    config: &EnvConfig,
    tables: &Tables,
    typed_literals: &HashMap<Span, (TypeId, i64)>,
    interner: &mut Interner,
) -> Result<Option<super::frames::EmittedProgram>, CompileError> {
    let (loaded, app_root) = unit;
    // FS5-Arena: arm the alloc retarget + loop-bound table. The crash trail's
    // capacity joins them (ruling #46 (2)): the emit path must know how deep
    // the chain can run BEFORE it lowers, because the number sizes the raise
    // cell and bounds every append. It comes off the ONE fold `ckc sizes`
    // reports, over the closure already in hand — never a second graph.
    let wiring = super::arena::arena_wiring(analysis, interner);
    let trail = super::sizes::loaded_trail_capacity(loaded, app_root);
    let seam = super::arena::seam_facts(analysis, wiring, interner, trail);
    let mut mono = super::mono::MonoTable::new(tables.bound_templates.clone());
    mono.dispatch_templates(crate::dispatch::template_providers(
        (&analysis.providers, &analysis.instances),
        config,
        interner,
        &analysis.lowered,
        &|id| tables.bound_templates.contains_key(&id),
    ));
    let resolved_main = resolve_fn_main(
        (f, name),
        analysis,
        tables,
        typed_literals,
        interner,
        &mut mono,
        seam,
    )?;
    let Some((scope, resolved, floor, pending)) = resolved_main else {
        return Ok(None);
    };

    // S1: discover + lower `main`'s transitive same-module callees (incl. its LC6
    // stamps); compile-time DI binds each interface op to its provider.
    let main_user_fns = crate::user_fns::discover_main_user_fns(
        f,
        scope,
        &resolved,
        &analysis.intrinsics,
        tables,
        &floor,
        interner,
        (&mut mono, pending),
        seam,
        &analysis.consts,
        &analysis.may_raise,
    )?;
    let (dispatch, mem_types, provider_fns, arena_fns, install) = lower_support_fns(
        (f, scope, &floor, &main_user_fns),
        config,
        wiring,
        loaded,
        analysis,
        tables,
        interner,
        seam,
        &mut mono,
    )?;

    let mut all_user_fns = user_fn_refs(&main_user_fns);
    all_user_fns.extend(user_fn_refs(&provider_fns));
    all_user_fns.extend(user_fn_refs(&arena_fns));
    let variants = build_variant_tags(interner);
    // FS4: an `Int` return makes `main`'s body value the exit code.
    let main_returns_int = main_returns_int(scope, name, tables, interner);

    let emitted = emit_freestanding_entry(
        &floor,
        &f.src,
        analysis,
        (&dispatch, &all_user_fns, &variants, &mem_types),
        main_returns_int,
        install,
    )?;
    // The declared half of the reconciliation is READ off each lowered fn: it
    // was laid out (`frames::declared_frame`) where its checked slots exist,
    // and nothing re-folds it here. Nothing to build a type layout for.
    let frames = super::frames::FrameReport::join(
        main_user_fns
            .iter()
            .chain(provider_fns.iter())
            .chain(arena_fns.iter()),
        &emitted.frames,
    );
    Ok(Some(super::frames::EmittedProgram {
        object: emitted.bytes,
        frames,
    }))
}

/// The one entry emit (FS8) — freestanding. A body reaching a leaf with no
/// freestanding lowering fails codegen honestly (no libc fallback exists).
/// `parts` bundles the three codegen maps so the arg list stays readable.
fn emit_freestanding_entry(
    floor: &floor_ir::Body,
    src: &str,
    analysis: &ClosureAnalysis,
    parts: (&OpDispatch, &[UserFn<'_>], &VariantTags, &MemTypes),
    main_returns_int: bool,
    install: Option<FnId>,
) -> Result<ck_codegen::EmittedObject, CompileError> {
    let (dispatch, user_fns, variants, mem_types) = parts;
    ck_codegen::emit_fn_main_object_freestanding(
        floor,
        src,
        &analysis.intrinsics,
        dispatch,
        user_fns,
        analysis.asserts,
        variants,
        mem_types,
        &analysis.reshape,
        main_returns_int,
        install,
        // The `--opt` level rides the closure analysis (one chokepoint,
        // `analyze_closure`); a backend setting, not a lowering fact.
        analysis.opt,
    )
    .map_err(CompileError::Codegen)
}

/// What one `fn main` compile lowers BESIDE `main` + its same-module callees:
/// the compile-time DI dispatch (built here, over the entry + its same-module and
/// cross-module direct callee bodies), the FS4 turbofish width map, the FS3
/// dispatched CkLang provider fns, the FS5 arena-unit fns, and the entry's install
/// fn (when the program allocates).
type SupportFns<'a> = (
    OpDispatch,
    MemTypes,
    Vec<LoweredUserFn<'a>>,
    Vec<LoweredUserFn<'a>>,
    Option<FnId>,
);

/// Lower the support tiers around an already-lowered `main` (the
/// `try_emit_fn_main` split under the R4 cap; `entry` is the file/scope/
/// floor/user-fn context that stage produced):
///
/// - **FS4** — settle each `Floor::{load,store}::<T>`
///   call's `T` (the turbofish) into the codegen width map, over `main`'s
///   body and every same-module user fn; read off each fn's OWN module CST
///   at the callee span (the cross-module lowerings merge their modules'
///   entries into the same span-keyed map).
/// - **FS3** — lower each dispatched **CkLang** provider fn (e.g.
///   `StdoutLog::info`, body `Floor::write_bytes(1, msg words)`) as a user fn —
///   cross-module, over the syscall leaf. Empty on a provider-free
///   path (its providers are still `= intrinsic`).
/// - **FS5-Arena** — when the lowered program allocates, lower the CkLang
///   arena unit + hand back the entry's install fn ([`lower_arena_unit`]).
#[allow(clippy::too_many_arguments)] // the try_emit_fn_main split under the R4 cap: the entry context bundle plus the shared lowering inputs (incl. the LC6 mono registry).
fn lower_support_fns<'a>(
    entry: (
        &LoadedFile,
        &ModuleScope,
        &floor_ir::Body,
        &[LoweredUserFn<'_>],
    ),
    config: &EnvConfig,
    wiring: Option<super::arena::ArenaWiring>,
    loaded: &'a LoadedProject,
    analysis: &ClosureAnalysis,
    tables: &Tables,
    interner: &mut Interner,
    seam: SeamFacts,
    mono: &mut super::mono::MonoTable,
) -> Result<SupportFns<'a>, CompileError> {
    let (f, _scope, floor, main_user_fns) = entry;
    let mut mem_types = MemTypes::new();
    collect_entry_mem_types(entry, tables, interner, &mut mem_types)?;
    // FS6 + the slot-fn law: lower the entry's cross-module DIRECT callees FIRST —
    // the meta/supervisor floor AND the app actor's `spawn` slot body, which
    // Bootstrap calls directly (`Main::Main::spawn()`; a slot is an ordinary fn).
    // Dispatch-independent (lowering preserves `Op` refs), so they join the
    // dispatch scan below — an interface op in a slot body dispatches like one in
    // `fn main`. No providers lowered yet, so the exclusion set is empty here.
    let cross = cross_module_callees(floor, main_user_fns, &[], (&analysis.intrinsics, wiring));
    let mut direct_fns = lower_cross_module_fns(
        cross,
        loaded,
        analysis,
        tables,
        interner,
        seam,
        &mut mem_types,
        mono,
    )?;
    // Compile-time DI over every dispatch-independent body: entry + same-module +
    // the cross-module direct callees just lowered.
    let dispatch = super::di::resolve_dispatch(
        floor,
        main_user_fns,
        &direct_fns,
        (&analysis.providers, &analysis.instances),
        config,
        interner,
        &crate::load::display_path(&f.path),
        &f.src,
        &analysis.lowered,
        &analysis.provider_diags,
    )?;
    // FS3: lower each dispatched CkLang provider, skipping any already lowered as a
    // direct callee (a fn both directly called and dispatched-to lowers once).
    let already: std::collections::HashSet<FnId> = direct_fns.iter().map(|u| u.fn_id).collect();
    let mut provider_fns = lower_dispatched_providers(
        &dispatch,
        &already,
        loaded,
        analysis,
        tables,
        interner,
        seam,
        &mut mem_types,
        mono,
    )?;
    provider_fns.append(&mut direct_fns);
    let (install, arena_fns) = lower_arena_unit(
        wiring,
        (floor, main_user_fns, &provider_fns),
        loaded,
        analysis,
        tables,
        interner,
        (seam, &mut mem_types),
        mono,
    )?;
    Ok((dispatch, mem_types, provider_fns, arena_fns, install))
}

/// Collect the FS4 turbofish width entries of the entry floor + its same-module
/// user fns into `mem_types`. Split from [`lower_support_fns`] to keep it under
/// the R4 fn-LoC cap. The entry floor is a plain body (`None`); each user fn — a
/// monomorphized LC6 stamp included — keys its per-stamp widths under its own
/// `FnId`.
fn collect_entry_mem_types(
    entry: (
        &LoadedFile,
        &ModuleScope,
        &floor_ir::Body,
        &[LoweredUserFn<'_>],
    ),
    tables: &Tables,
    interner: &mut Interner,
    mem_types: &mut MemTypes,
) -> Result<(), CompileError> {
    let (f, scope, floor, main_user_fns) = entry;
    let mem_bodies: Vec<(Option<FnId>, &floor_ir::Body)> = std::iter::once((None, floor))
        .chain(main_user_fns.iter().map(|u| (Some(u.fn_id), &u.body)))
        .collect();
    collect_mem_types(
        &f.tree,
        &f.src,
        scope,
        &mem_bodies,
        interner,
        (&tables.field_types, &f.path),
        &tables.payload_types,
        mem_types,
    )
}

/// FS5-Arena: when any lowered body allocates (a retargeted
/// `Call(Arena::alloc)` reference in `bodies` = the entry floor + the
/// same-module user fns + the dispatched providers), lower the CkLang arena
/// unit itself — cross-module, like a provider — returning the entry's
/// install fn beside the lowered fns. A program that never allocates lowers
/// nothing extra (byte-identical binaries). `fs5` is the (seam facts,
/// mem-type sink) pair.
#[allow(clippy::too_many_arguments)] // the try_emit_fn_main split under the R4 cap: the wiring, the three lowered-body groups, the shared lowering context, and the LC6 mono registry.
fn lower_arena_unit<'a>(
    wiring: Option<super::arena::ArenaWiring>,
    bodies: (&floor_ir::Body, &[LoweredUserFn<'_>], &[LoweredUserFn<'_>]),
    loaded: &'a LoadedProject,
    analysis: &ClosureAnalysis,
    tables: &Tables,
    interner: &mut Interner,
    fs5: (SeamFacts, &mut MemTypes),
    mono: &mut super::mono::MonoTable,
) -> Result<(Option<FnId>, Vec<LoweredUserFn<'a>>), CompileError> {
    let (floor, main_user_fns, provider_fns) = bodies;
    let (seam, mem_types) = fs5;
    let wiring = wiring.filter(|w| {
        std::iter::once(floor)
            .chain(main_user_fns.iter().map(|u| &u.body))
            .chain(provider_fns.iter().map(|u| &u.body))
            .any(|b| body_references_fn(b, w.alloc))
    });
    let arena_fns = match wiring {
        Some(w) => lower_cross_module_fns(
            [w.alloc, w.install].into_iter().collect(),
            loaded,
            analysis,
            tables,
            interner,
            seam,
            mem_types,
            mono,
        )?,
        None => Vec::new(),
    };
    Ok((wiring.map(|w| w.install), arena_fns))
}

/// The **cross-module** direct `fn` callees of the entry (the `fn main` floor +
/// its same-module user fns + the dispatched providers) — every non-intrinsic
/// `Item(Fn)` callee that is NOT one of the already-lowered same-module /
/// provider fns. Same-module callees are already lowered (they appear in
/// `main_user_fns`); providers are already lowered; the remainder are the
/// cross-module direct calls (`Meta::crashed`) [`lower_cross_module_fns`] then
/// locates in whatever closure module holds them (a callee found in no module
/// simply drops, as in the provider fixpoint).
pub(super) fn cross_module_callees(
    floor: &floor_ir::Body,
    main_user_fns: &[LoweredUserFn<'_>],
    provider_fns: &[LoweredUserFn<'_>],
    excl: (
        &ck_codegen::IntrinsicTargets,
        Option<super::arena::ArenaWiring>,
    ),
) -> std::collections::BTreeSet<FnId> {
    let (intrinsics, wiring) = excl;
    let mut already: std::collections::HashSet<FnId> = main_user_fns
        .iter()
        .map(|u| u.fn_id)
        .chain(provider_fns.iter().map(|u| u.fn_id))
        .collect();
    if let Some(w) = wiring {
        already.insert(w.alloc);
        already.insert(w.install);
    }
    std::iter::once(floor)
        .chain(main_user_fns.iter().map(|u| &u.body))
        .chain(provider_fns.iter().map(|u| &u.body))
        .flat_map(|b| crate::user_fns::user_callees(b, intrinsics))
        .filter(|c| !already.contains(c))
        .collect()
}

/// Whether `body` references the fn `target` — the FS5 "does this program
/// allocate?" probe (an armed allocation is a `Ref` to `Arena::alloc`).
pub(super) fn body_references_fn(body: &floor_ir::Body, target: FnId) -> bool {
    body.iter().any(|e| {
        matches!(e.kind, ExprKind::Ref(floor_ir::Resolution::Item(ItemRef::Fn(id))) if id == target)
    })
}

/// Whether `main` is declared `-> Int` (FS4): its body's computed value becomes
/// the process exit code, so a `-> Int` `fn main` emits its body as a value and
/// returns it rather than exiting `0`. Read off the project-global signature
/// table (LC1 — no per-module re-lift).
fn main_returns_int(
    scope: &ModuleScope,
    name: &str,
    tables: &Tables,
    interner: &mut Interner,
) -> bool {
    let main_sym = interner.intern(name);
    let Some(ItemRef::Fn(fn_id)) = scope.lookup(main_sym).map(|e| e.item) else {
        return false;
    };
    tables
        .signatures
        .fn_signature(fn_id)
        .is_some_and(|s| ck_types::is_word_int_ty(&s.ret, interner))
}

/// Merge the FS4 machine-op width entries of `bodies` (fns of ONE module, whose
/// CST is `tree`) into `mem` ([`MemTypes`]): for every turbofished `Call`
/// (`load::<T>` / `fcvt_from_sint::<To, _>` / a width-coercion leaf
/// `ireduce`/`sextend`/`uextend::<_, To>`), record the call's **result-type**
/// width, keyed by `(callee span, stamp)`. The result type is the pinned target
/// (`T` for `load`, `To` for a conversion) and — crucially — is already
/// SUBSTITUTED in a monomorphized stamp's Floor IR (`TypeckResults::substituted`),
/// so a generic body's `Floor::load::<T>` records the concrete stamp width
/// without re-resolving the turbofish. The `stamp` component (`Some(fn_id)` for a
/// monomorphized copy, `None` for a plain / entry body) disambiguates the SHARED
/// template span across monomorphizations.
///
/// A non-turbofished call (`address_at` / `os_acquire` / a user call) contributes
/// nothing (the turbofish presence gate); a turbofished non-`Memory` call would
/// (harmless — codegen only reads the map for the machine-op leaves).
///
/// **E0743 width refusal:** `Floor::{store,load}::<T>` are pure ONE-word machine
/// leaves (`intrinsic.store`/`.load`, emitted 1:1). A multi-word `T` — a `Region`
/// is two words — moved through them would silently store/reload a single frame
/// word (the value's frame POINTER), not the value. It is REFUSED on the
/// SUBSTITUTED Floor IR type (the value stored, or the value loaded), so a
/// substituted multi-word stamp is refused too — layout-derived (the flattened
/// machine-word count via the record value law), never the type's name;
/// `size_of`/`address_at` are exempt (they take a width, not a value).
/// `ck_lower` stays free of `ck_types`: the driver reads the widths here and
/// hands them down.
///
/// The `sizeof` fold reaches `List` by its **canonical `TypeId`**
/// (`Interner::list_id()`), not `scope.lookup(intern("List"))`
/// (values-determinism, rule V6b). An app module imports nothing — a cross-unit
/// type binds through the project-global roster — so a per-module scope lookup
/// for a stdlib type always misses, and a miss here silently drops the
/// `sizeof::<List<…>>` fold instead of failing. That same shape in
/// `list_literal_nominal` cost the language compile-time size determinism on
/// every list literal.
#[allow(clippy::too_many_arguments)] // the FS4 width inputs (tree/src/scope/bodies/interner/field-types+path) plus the payload-type table the `sizeof` fold needs to size an or-union `T`.
pub(super) fn collect_mem_types(
    tree: &ck_syntax::SyntaxNode,
    src: &str,
    scope: &ModuleScope,
    // Each body paired with the stamp it is emitted under: `Some(fn_id)` for a
    // monomorphized LC6 copy (its per-stamp width), `None` for a plain / entry
    // body (the shared width).
    bodies: &[(Option<FnId>, &floor_ir::Body)],
    interner: &mut Interner,
    // The FS4 width refusal's inputs: `T`'s layout comes from the record value
    // law over `field_types`; a refusal renders against the module's `path`.
    refusal: (&FieldTypeTable, &std::path::Path),
    // The payload-type table completing the record-layout law — needed to size a
    // `sizeof::<T>()` whose `T` has `data`-payload fields (an or-union).
    payloads: &ck_types::PayloadTypeTable,
    mem: &mut MemTypes,
) -> Result<(), CompileError> {
    let (field_types, path) = refusal;
    let list_id = interner.list_id();
    for (stamp, body) in bodies {
        for (i, expr) in body.iter().enumerate() {
            // The compile-time scalar folds (`super::const_fold`): a
            // `sizeof::<T>()` call and a `T.<attr>` attribute read — §1.1's two
            // surfaces of the ONE size query, handled together and before the
            // machine-op width path (neither names a `store`/`load` leaf).
            if super::const_fold::try_fold(
                (body, expr),
                (tree, src, scope),
                (interner, field_types, payloads, list_id),
                (*stamp, path),
                mem,
            )? {
                continue;
            }
            let ExprKind::Call { callee, args } = &expr.kind else {
                continue;
            };
            let call_id = floor_ir::ExprId(u32::try_from(i).expect("Floor IR expr index fits u32"));
            let callee_span = body.expr(*callee).span;
            // Presence gate: only a turbofished call carries a machine-op target
            // width (`load`/`store`/`size_of`/`fcvt_from_sint`/the coercion
            // leaves). The lifted VALUE is discarded — a stamp's `::<T>` is a
            // generic param — the width comes from the substituted RESULT type.
            if ck_types::read_call_turbofish_type(tree, callee_span, src, scope, interner).is_none()
            {
                continue;
            }
            // E0743: refuse a multi-word value through the one-word `store`/`load`
            // leaf, checked on the substituted Floor IR type — the value STORED
            // (the last arg) or the value LOADED (the call result).
            if let Some(op) = store_or_load_op(src, callee_span) {
                let moved = match op {
                    "store" => args.last().copied(),
                    _ => Some(call_id),
                };
                if let Some(mv) = moved
                    && let Some(ty) = body.type_of(mv)
                    && let Some(repr) = super::record_abi::value_repr_of(interner, field_types, ty)
                    && repr.word_count() > 1
                {
                    let diag =
                        e0743_multiword_leaf(op, ty, repr.word_count(), callee_span, interner);
                    return Err(CompileError::FrontEnd(super::render_all(
                        std::slice::from_ref(&diag),
                        &crate::load::display_path(path),
                        src,
                    )));
                }
            }
            // The recorded width is the call's RESULT type — the pinned target
            // (`T` for `load`, `To` for a conversion), already substituted for a
            // stamp. `store`'s `Unit` result yields nothing (its entry is unused;
            // the value's own width drives the emit).
            if let Some(ty) = body.type_of(call_id)
                && let Some(kind) = scalar_kind_of(ty, interner, field_types)
            {
                mem.insert(callee_span, *stamp, kind);
            }
        }
    }
    Ok(())
}

/// The `store` / `load` machine-op a turbofished callee names, read off the
/// callee's source text (the leaf FUNCTION name, never a type name) — the FS4
/// width path's scope guard so the multi-word refusal (E0743) fires ONLY on the
/// one-word `Floor::{store,load}` leaves, not on `size_of`/`address_at` (which
/// take a width) or an ordinary generic call passing a record by value.
fn store_or_load_op(src: &str, callee_span: Span) -> Option<&'static str> {
    let text = src.get(callee_span.start.to_usize()..callee_span.end.to_usize())?;
    // Drop the turbofish (`::<T>`), then take the final path segment.
    let head = text.split("::<").next().unwrap_or(text);
    match head.rsplit("::").next().unwrap_or("").trim() {
        "store" => Some("store"),
        "load" => Some("load"),
        _ => None,
    }
}

/// **E0743** — a multi-word `T` through the one-word `Floor::{store,load}` leaf
/// (the FS4 width refusal). Names the leaf, the type, and its machine-word
/// count, and points at `Alloc::{read,write}::<R>` as the multi-word home.
fn e0743_multiword_leaf(
    op: &str,
    ty: &Ty,
    words: u32,
    callee_span: Span,
    interner: &Interner,
) -> Diagnostic {
    let ty_str = ck_types::display(ty, interner).to_string();
    Diagnostic::error(
        "E0743",
        format!(
            "`Floor::{op}::<{ty_str}>` moves a {words}-word value through a \
             one-word machine leaf: `{ty_str}` lowers to {words} machine words, \
             but `Floor::store`/`Floor::load` each move EXACTLY one (`intrinsic.\
             store`/`.load`, emitted 1:1). Persisting `{ty_str}` here would store \
             a single frame word (the value's frame pointer), not the value. \
             Persist each word through its own one-word slot (a `store::<usize>` \
             per field, reconstructing the value at `load`), or use \
             `Alloc::write::<{ty_str}>` / `Alloc::read::<{ty_str}>` — the typed \
             multi-word persistence home (plan_handles.md).",
        ),
        callee_span,
    )
}

/// Map a turbofish `T` to its general [`ValueRepr`] (the FS4 width/Cranelift-type
/// carrier) — by SHAPE: a scalar leaf → [`ValueRepr::Scalar`] at its genuine
/// width (EVERY `u8`…`u64`/`f8`…`f64`, the ONE generic sub-word law — `u16`/`u32`
/// and the float widths ride it, no bucket drops them), a **`newtype`** → the
/// [`ValueRepr::Flat`] descriptor its declaration spells (`String`'s and
/// `List`'s identical `(position, len)`), a non-leaf nominal (a lowered
/// variant) → [`ValueRepr::Variant`]; any other shape contributes no entry. No
/// name appears in the decision.
fn scalar_kind_of(
    ty: &Ty,
    interner: &ck_hir::Interner,
    field_types: &FieldTypeTable,
) -> Option<ValueRepr> {
    if let Some(repr) = ck_types::leaf_repr_of(ty, interner) {
        return Some(ValueRepr::Scalar(repr));
    }
    // A `newtype`'s declared descriptor, resolved BEFORE the generic
    // nominal → variant arm (a `newtype` is an ordinary nominal here).
    if let Some(repr @ ValueRepr::Flat(_)) =
        super::record_abi::value_repr_of(interner, field_types, ty)
    {
        return Some(repr);
    }
    match ty {
        Ty::Nominal { .. } => Some(ValueRepr::Variant),
        _ => None,
    }
}

/// What [`resolve_fn_main`] hands back for a file that declares `fn main`:
/// the module's scope, its resolved bodies, the lowered typed Floor IR of
/// `main`, and the LC6 stamps `main`'s own generic calls minted (the
/// discovery worklist's seed).
type ResolvedMain<'a> = (
    &'a ModuleScope,
    ResolvedModule,
    floor_ir::Body,
    Vec<super::mono::PendingStamp>,
);

/// Locate `f`'s `fn main` and resolve its body to Floor IR. `Ok(None)` if `f`
/// declares no `fn main` (or its module / scope / `main` binding is absent); `Err`
/// for an un-bodied or un-resolved `main`. Returns the module's scope, its
/// resolved bodies (owned — the caller reuses them for user-fn discovery), the
/// lowered `main` body, and the LC6 stamps `main`'s own generic calls minted
/// (the discovery worklist's seed).
#[allow(clippy::too_many_arguments)] // the resolve-main context plus the exotic-literal fold map threaded to `lower_main_floor` (slice 8d·i·b).
fn resolve_fn_main<'a>(
    (f, name): (&'a LoadedFile, &str),
    analysis: &'a ClosureAnalysis,
    tables: &Tables,
    typed_literals: &HashMap<Span, (TypeId, i64)>,
    interner: &mut Interner,
    mono: &mut super::mono::MonoTable,
    seam: SeamFacts,
) -> Result<Option<ResolvedMain<'a>>, CompileError> {
    let Some(fn_decl) = find_fn(&f.tree, &f.src, name) else {
        return Ok(None);
    };
    let Some(module_id) = f
        .module_name()
        .and_then(|name| analysis.linked.modules.module(interner.intern(name)))
    else {
        return Ok(None);
    };
    let Some(scope) = analysis.linked.modules.scope(module_id) else {
        return Ok(None);
    };
    let main_sym = interner.intern(name);
    let Some(ItemRef::Fn(fn_id)) = scope.lookup(main_sym).map(|e| e.item) else {
        return Ok(None);
    };
    let resolved = resolve_module_bodies(
        &f.tree,
        &f.src,
        scope,
        &analysis.linked.modules,
        &analysis.effects,
        interner,
    );
    let body_idx = *resolved
        .bodies_by_fn
        .get(&fn_id)
        .ok_or_else(|| CompileError::NoMain("ckc: `main` has no resolved body".to_owned()))?;
    let body_node = fn_decl
        .body()
        .ok_or_else(|| CompileError::NoMain("ckc: `main` has no body".to_owned()))?;
    let (floor, pending) = lower_main_floor(
        f,
        (fn_decl, body_node, fn_id),
        (scope, &resolved, body_idx),
        analysis,
        tables,
        typed_literals,
        interner,
        (mono, seam),
    )?;
    Ok(Some((scope, resolved, floor, pending)))
}

/// Lower `main`'s HIR body to typed Floor IR (LC1) with its variant facts
/// (LC2/LC5) and its LC6 monomorphization stamps: each manifest generic
/// instantiation in the body mints a stamp the pass retargets the callee to;
/// the minted stamps are returned as the discovery worklist's seed.
#[allow(clippy::too_many_arguments)] // the split of `resolve_fn_main` under the R4 cap: the file, the (decl, body, id) triple, the (scope, resolved-body) pair, the closure analysis, the tables, the exotic-literal fold map, the interner, and the (LC6 registry, seam facts) pair.
fn lower_main_floor(
    f: &LoadedFile,
    main: (ck_syntax::FnDecl<'_>, &ck_syntax::SyntaxNode, FnId),
    scope_module: (&ModuleScope, &ResolvedModule, usize),
    analysis: &ClosureAnalysis,
    tables: &Tables,
    typed_literals: &HashMap<Span, (TypeId, i64)>,
    interner: &mut Interner,
    stamping: (&mut super::mono::MonoTable, SeamFacts),
) -> Result<(floor_ir::Body, Vec<super::mono::PendingStamp>), CompileError> {
    let (fn_decl, body_node, fn_id) = main;
    let (scope, resolved, body_idx) = scope_module;
    let (mono, seam) = stamping;
    let resolved_body = &resolved.bodies[body_idx];
    // `typed_literals` (slice 8d·i·b) lowers a claimed literal to its folded word;
    // an empty map is the byte-identical no-op path.
    let hir = lower_body_typed(body_node, resolved_body, &f.src, interner, typed_literals);
    // LC1: `main`'s real `TypeckResults`, re-checked against the project tables.
    let mut types = typecheck::fn_body_types(
        fn_decl,
        &hir,
        resolved_body,
        fn_id,
        tables,
        &f.src,
        scope,
        interner,
    );
    // LC6: each of `main`'s own generic call sites mints a stamp.
    let mut pending = Vec::new();
    let mut stamps = super::mono::stamps_for_body(
        &hir,
        &types,
        &analysis.intrinsics,
        interner,
        mono,
        &mut pending,
        None,
    )?;
    // The §2a actor-lifecycle entry: settle each turbofish-pinned qualified
    // trait call (`Actor::start::<Main::Main>()`) to its coherence-selected
    // impl method through the same span-keyed retarget channel.
    super::mono::settle_pinned_trait_calls(
        &hir,
        &f.tree,
        &f.src,
        scope,
        tables,
        interner,
        (&mut stamps, &mut types),
    );
    let variant_facts = build_variant_facts(
        &f.tree,
        &f.src,
        scope,
        &hir,
        interner,
        &tables.payload_types,
        &tables.field_types,
    );
    // LC10 raise facts — inert when the whole closure never raises.
    let raise_facts = super::raise::build_raise_facts(
        interner,
        &tables.field_types,
        resolved,
        &analysis.may_raise,
    );
    // FC-a/FC-b: `main` passes records + mixed unions by value under the shared ABI table.
    let record_layouts = super::record_abi::build_abi_layouts(interner, tables);
    // T-1b: settle `main`'s resolved trait-method calls to their impl `FnId`s.
    let method_impls = super::mono::method_impls_for_body(&hir, &types, interner, tables);
    let floor = ck_lower::lower_body_full(
        &hir,
        &types,
        &f.src,
        ck_lower::ListMethods::default(),
        &super::local_binder_names(resolved_body),
        &variant_facts,
        &record_layouts,
        (interner.string_id(), interner.list_id()),
        &stamps,
        &method_impls,
        &analysis.consts,
        &raise_facts,
        seam.arena,
        seam.bounds,
        // `fn main` is never a generated `impl Actor<T>` body, so it carries
        // no region/release/receiver seat — but an ENTRY SHELL's `fn main` IS
        // where the boot expansion writes its PLACEMENT placeholders (owner
        // ruling #43), and those are seats. The one lookup serves both: a page
        // with neither returns the empty table, byte-identical to before.
        &super::seat_resolve::seat_facts_for(f, resolved_body, tables),
        // The crash trail: the unit's capacity + this fn's DECLARATION span.
        ck_lower::TrailFacts::for_body(seam.trail_capacity, fn_decl.name().map(|n| n.span)),
    )
    .map_err(CompileError::Lowering)?;
    Ok((floor, pending))
}

/// Lower each **dispatched CkLang provider fn** as a codegen user fn (FS3): an
/// interface op (`Log::info`) dispatches to a provider `fn` (`StdoutLog::info`)
/// whose body is now real CkLang over a syscall leaf, so it must be emitted like
/// any user fn — not routed to a floor symbol. The provider lives in the stdlib
/// closure, not the app module, so this is cross-module: it locates each target
/// `FnId`'s declaration in whatever closure module holds it, resolves that
/// module's bodies, and lowers the body. Transitive `Item(Fn)` callees are lowered
/// too (a bounded fixpoint over `done`). Providers still bodied `= intrinsic` (the
/// legacy shape) are filtered out — dispatch used to route them straight to
/// their `ck_rt` symbol, so there is nothing to lower. A provider fn outside the
/// codegen frame surfaces at emit (a backend error), not here.
#[allow(clippy::too_many_arguments)] // the FS3 provider fixpoint grew the shared LC6 mono registry, threaded so cross-module provider bodies can stamp their own generic calls.
pub(super) fn lower_dispatched_providers<'a>(
    dispatch: &OpDispatch,
    already: &std::collections::HashSet<FnId>,
    loaded: &'a LoadedProject,
    analysis: &ClosureAnalysis,
    tables: &Tables,
    interner: &mut Interner,
    seam: SeamFacts,
    mem_types: &mut MemTypes,
    mono: &mut super::mono::MonoTable,
) -> Result<Vec<LoweredUserFn<'a>>, CompileError> {
    let targets: std::collections::BTreeSet<FnId> = dispatch
        .provider_fns()
        .into_iter()
        .filter(|fn_id| !analysis.intrinsics.contains(*fn_id) && !already.contains(fn_id))
        .collect();
    lower_cross_module_fns(
        targets, loaded, analysis, tables, interner, seam, mem_types, mono,
    )
}
