//! Slice N4 — module & cross-module qualified-path resolution.
//!
//! [`resolve_qualified`] resolves a multi-segment value-position path
//! (`Geometry::double`, `Log::info`) against the linked
//! [`ProjectModuleTable`](crate::ProjectModuleTable) and the
//! [`ProjectEffectTable`](crate::ProjectEffectTable). It anchors the head
//! segment to a visible module or effect, narrows each subsequent segment, and
//! enforces two cross-module rules
//! (`docs/impl/resolution/N4-qualified-paths.md`):
//!
//! - **Privacy (E0302).** A declaration reached from *outside* its module that
//!   is not in the module's header (`Visibility::Private`) cannot be named.
//! - **Kind (E0303).** A value position expects a value-like final segment;
//!   resolving a type there (a `record` / `data` reached via `Mod::Type`) is a
//!   wrong-kind reference.
//!
//! An unresolved head, or a segment that names nothing in the module / effect
//! it narrows, is **E0301** (the qualified-path half of the code N3 reserved
//! for it). Module-cycle detection is upstream at the linker (E0601); N4 walks
//! the already-acyclic graph.
//!
//! ## Two deferred boundaries (point and stop)
//!
//! - **Data variants.** A head that is a *same-module type* (`Color::Red`) — or
//!   a `Mod::Type::Variant` whose middle segment is a type — is a variant
//!   access. Variant collection is not yet done (N1 records only the `data`
//!   type's name), so N4 records nothing and leaves it for that later slice,
//!   exactly as N3 deferred *every* qualified path to here.
//! - **Type-position paths.** `Net::Tcp::Socket` in a type annotation is also a
//!   cross-module reference, but the resolver does not yet walk type positions
//!   (no annotation — single- or multi-segment — is resolved today). N4 owns
//!   value-position paths; the type-position axis arrives with the type walk.

use ck_diag::Diagnostic;
use ck_hir::{
    EffectId, Interner, ItemRef, ModuleId, ModuleScope, OpId, Symbol, TypeId, Visibility,
};
use ck_span::Span;
use ck_syntax::{NameToken, PathExpr};

use crate::bodies::Resolution;
use crate::{ProjectEffectTable, ProjectModuleTable};

/// The fixed context a qualified path resolves against: the source text, the
/// module the path appears *in* (for the same-module privacy exemption), and
/// the project-global module + effect tables.
pub(crate) struct PathCx<'a> {
    pub src: &'a str,
    pub current: ModuleId,
    pub modules: &'a ProjectModuleTable,
    pub effects: &'a ProjectEffectTable,
    pub current_scope: &'a ModuleScope,
}

/// Resolve a qualified (multi-segment) value-position `path`.
///
/// Returns `Some(resolution)` to record at the path's head span — including
/// [`Resolution::Unresolved`] when a diagnostic was emitted — or `None` when
/// the path is *deferred* (a data-variant access, recorded by no one yet).
pub(crate) fn resolve_qualified(
    cx: &PathCx,
    path: PathExpr,
    interner: &mut Interner,
    diags: &mut Vec<Diagnostic>,
) -> Option<Resolution> {
    let segs: Vec<NameToken> = path.segments().collect();
    // A trailing `::` with no following segment is a parser error already
    // diagnosed; nothing to anchor.
    let head = *segs.first()?;
    let head_sym = interner.intern(head.text(cx.src));

    match classify_head(cx.current_scope, cx.modules, head_sym) {
        // A same-module type as the head is a data-variant access (`Color::Red`).
        // Resolve the variant name in the type's `DataInfo` table; non-data
        // types or unknown variant names fall through to a wrong-kind /
        // unresolved diagnostic. ONE generic name-collision law first: a
        // variant-less type (a `record` — no variant namespace to navigate)
        // whose name ALSO names a visible module is module navigation, not a
        // variant access — the §2a actor-page shape, where `mod Supervisor`
        // declares `record Supervisor` and `Supervisor::deregister` inside its
        // own page must keep reaching the module's fns.
        HeadKind::SameModuleType => {
            if let Some(module) = record_head_module_fallback(cx, head_sym, interner) {
                narrow_in_module(cx, module, &segs, interner, diags)
            } else {
                Some(resolve_same_module_variant(
                    cx, head_sym, &segs, interner, diags,
                ))
            }
        }
        HeadKind::Module(module) => narrow_in_module(cx, module, &segs, interner, diags),
        HeadKind::Other => {
            if let Some(effect) = cx.effects.effect(head_sym) {
                Some(narrow_in_effect(cx, effect, &segs, interner, diags))
            } else if let Some(parent_id) = interner.nominal_id(head_sym) {
                // `Marker::Prefix` — the head names a `data` type declared in
                // ANOTHER root unit (`Marker` lives in `LiteralDSL`, referenced
                // unqualified from `Types`). It is not in the current scope and
                // not a module name, so it fell through to `Other`; the
                // project-global nominal roster (`nominal_id`) still holds it.
                // Resolve `Type::Variant` by the SAME law a same-module
                // `Color::Red` follows — the cross-unit fn/variant paths already
                // resolve through `narrow_in_module`; this closes the two-segment
                // `Type::Variant` case where the head is the type, not its module.
                let parent_name = interner
                    .resolve(interner.type_data(parent_id).name)
                    .to_owned();
                Some(resolve_variant_access(
                    cx,
                    parent_id,
                    &parent_name,
                    &segs,
                    interner,
                    diags,
                ))
            } else {
                diags.push(unresolved_head(head.text(cx.src), head.span));
                Some(Resolution::Unresolved)
            }
        }
    }
}

/// Resolve a qualified path in *constructor* position — the head type of a
/// record literal (`Error::OutOfMemory {}`, `Geometry::Point { … }`). The final
/// segment must name a **type**, which the literal constructs.
///
/// This is value-position work: a record literal is a value expression. But
/// [`resolve_qualified`]'s [`value_or_wrong_kind`] rejects a type in value
/// position (E0303), which is right for `let x = Mod::SomeType` and wrong for a
/// constructor head — so constructor heads get this narrow, which accepts the
/// type. (The deferred type-position axis is type *annotations* like
/// `x: Net::Tcp::Socket`; a constructor head is not that.)
///
/// A non-module head (a same-module type is a *bare* single segment, resolved by
/// the body resolver; an effect or unknown head is not a record type) defers to
/// [`resolve_qualified`] so the existing value-position diagnostics apply. A
/// `Mod::Data::Variant { … }` (three-segment) variant constructor is deferred
/// with the rest of cross-module variant access (`None`, recorded by no one).
pub(crate) fn resolve_constructor_path(
    cx: &PathCx,
    path: PathExpr,
    interner: &mut Interner,
    diags: &mut Vec<Diagnostic>,
) -> Option<Resolution> {
    let segs: Vec<NameToken> = path.segments().collect();
    let head = *segs.first()?;
    let head_sym = interner.intern(head.text(cx.src));
    // A same-module type head (`record Sink` inside `mod Sink`) takes the SAME
    // record/module fallback `resolve_qualified` applies (§2a actor-page
    // shape) — without it, a self-qualified constructor head on an actor's
    // own module (`Sink::Report { }`, generated by a self-send) fell through
    // to the value-position path below and mis-fired E0303 ("Report is a
    // type") for what is legitimately a constructor head.
    let module = match classify_head(cx.current_scope, cx.modules, head_sym) {
        HeadKind::Module(module) => module,
        HeadKind::SameModuleType => match record_head_module_fallback(cx, head_sym, interner) {
            Some(module) => module,
            None => return resolve_qualified(cx, path, interner, diags),
        },
        HeadKind::Other => return resolve_qualified(cx, path, interner, diags),
    };
    let item_seg = *segs.get(1)?;
    let scope = cx.modules.scope(module)?;
    let item_sym = interner.intern(item_seg.text(cx.src));
    let module_name = || {
        interner
            .resolve(interner.module_data(module).name)
            .to_owned()
    };
    let Some(entry) = scope.lookup(item_sym) else {
        diags.push(not_in_namespace(
            item_seg.text(cx.src),
            "module",
            &module_name(),
            item_seg.span,
        ));
        return Some(Resolution::Unresolved);
    };
    if module != cx.current && entry.vis == Visibility::Private {
        diags.push(private_access(
            item_seg.text(cx.src),
            &module_name(),
            item_seg.span,
        ));
        return Some(Resolution::Unresolved);
    }
    // `Mod::Data::Variant { … }` — a variant constructor, deferred with the rest
    // of cross-module variant access.
    if segs.len() > 2 {
        return None;
    }
    match entry.item {
        ItemRef::Type(_) => Some(Resolution::Item(entry.item)),
        // A non-type named in constructor position is wrong-kind; reuse the
        // value-position diagnostic so the message is consistent.
        other => Some(value_or_wrong_kind(other, &item_seg, cx.src, diags)),
    }
}

/// What a qualified path's head segment names. Shared by N4 resolution
/// ([`resolve_qualified`]) and L5 graph-building ([`crate::graph`]) so both
/// classify a head identically — the single check the
/// [module-system docs](../../../docs/impl/module-system/README.md#the-slice-cascade)
/// call out as shared between the two passes.
pub(crate) enum HeadKind {
    /// The head is a *type* in the current module — a `Color::Red` data-variant
    /// access. Variant collection has not landed, so it carries no module edge.
    SameModuleType,
    /// The head names a module in the project table (a cross-module reference,
    /// or the current module itself).
    Module(ModuleId),
    /// Neither — an effect operation or an unresolved head; no module edge.
    Other,
}

/// Classify a qualified path's `head` against the current module's `scope` and
/// the project module table.
///
/// A same-module type takes precedence (the deferred variant access), then a
/// name in the module table is a module reference; flat top-level uniqueness
/// (E0304) and global module-name uniqueness (E0602) make this unambiguous.
pub(crate) fn classify_head(
    current_scope: &ModuleScope,
    modules: &ProjectModuleTable,
    head: Symbol,
) -> HeadKind {
    if matches!(current_scope.lookup(head), Some(e) if matches!(e.item, ItemRef::Type(_))) {
        return HeadKind::SameModuleType;
    }
    match modules.module(head) {
        Some(module) => HeadKind::Module(module),
        None => HeadKind::Other,
    }
}

/// The module a variant-less same-module type head falls back to, if any: the
/// head's scope entry is a `Type` with NO `DataInfo` (a `record` — records
/// have no variant namespace, so `Record::x` can never be a variant access)
/// AND the same name is a visible module. The §2a actor-page shape (`record
/// Supervisor` inside `mod Supervisor`) is the motivating collision; the law
/// is generic — any record/module name pair resolves the path as module
/// navigation.
fn record_head_module_fallback(cx: &PathCx, head: Symbol, interner: &Interner) -> Option<ModuleId> {
    let entry = cx.current_scope.lookup(head)?;
    let ItemRef::Type(type_id) = entry.item else {
        return None;
    };
    if interner.data_info(type_id).is_some() {
        return None;
    }
    cx.modules.module(head)
}

/// Resolve a same-module data-variant access (`Color::Red`, `Maybe::None`):
/// `segs[0]` is the parent type's name (already classified as
/// [`HeadKind::SameModuleType`]); `segs[1]` is the variant name. The variant
/// table for the parent lives on the interner ([`Interner::data_info`]).
///
/// Diagnostics:
/// - `segs[0]` is a `record` (not a `data` type) → returns unresolved silently
///   (records have no variant table; a same-module head was already validated
///   as a type by [`classify_head`]).
/// - `segs[1]` is not a variant of the data type → **E0301** unresolved.
/// - A third+ segment after the variant → **E0301** on the stray segment
///   (variants have no nested namespace).
/// - Missing variant segment → returns [`Resolution::Unresolved`] silently
///   (the parser already diagnosed the trailing `::`).
fn resolve_same_module_variant(
    cx: &PathCx,
    head: Symbol,
    segs: &[NameToken],
    interner: &mut Interner,
    diags: &mut Vec<Diagnostic>,
) -> Resolution {
    let entry = cx
        .current_scope
        .lookup(head)
        .expect("classify_head: same-module type");
    let ItemRef::Type(parent_id) = entry.item else {
        return Resolution::Unresolved;
    };
    let parent_name = interner
        .resolve(interner.type_data(parent_id).name)
        .to_owned();
    resolve_variant_access(cx, parent_id, &parent_name, segs, interner, diags)
}

/// Resolve a data-variant access `Parent::Variant` given the already-found
/// parent `TypeId` and its display name — the law shared by same-module
/// (`Color::Red`, head resolved in the current scope) and cross-module
/// (`Marker::Prefix`, head resolved through the project-global nominal roster)
/// access. `segs[1]` is the variant name, looked up in the parent's
/// [`Interner::data_info`] table.
///
/// Diagnostics: `segs[1]` names no variant of the data type → **E0301**; a
/// third+ segment after the variant → **E0301** on the stray segment; a missing
/// variant segment → [`Resolution::Unresolved`] silently (parser already
/// diagnosed the trailing `::`).
fn resolve_variant_access(
    cx: &PathCx,
    parent_id: TypeId,
    parent_name: &str,
    segs: &[NameToken],
    interner: &mut Interner,
    diags: &mut Vec<Diagnostic>,
) -> Resolution {
    let Some(var_seg) = segs.get(1) else {
        return Resolution::Unresolved;
    };
    let var_text = var_seg.text(cx.src);
    let Some(vid) = lookup_variant(interner, parent_id, var_text) else {
        diags.push(not_in_namespace(
            var_text,
            "data type",
            parent_name,
            var_seg.span,
        ));
        return Resolution::Unresolved;
    };
    if segs.len() > 2 {
        let seg = segs[2];
        diags.push(unresolved_head(seg.text(cx.src), seg.span));
        return Resolution::Unresolved;
    }
    Resolution::Variant(vid)
}

/// Look up `variant_name` in `parent`'s [`DataInfo`] table on the interner.
/// Returns the variant's own [`TypeId`] if present.
fn lookup_variant(interner: &mut Interner, parent: TypeId, variant_name: &str) -> Option<TypeId> {
    let sym = interner.intern(variant_name);
    interner.data_info(parent).and_then(|info| {
        info.variants
            .iter()
            .find(|v| v.name == sym)
            .map(|v| v.type_id)
    })
}

/// Narrow `Module::item` (and the deferred `Module::Type::Variant`). The item
/// is `segs[1]`; privacy and kind are checked once it resolves.
fn narrow_in_module(
    cx: &PathCx,
    module: ModuleId,
    segs: &[NameToken],
    interner: &mut Interner,
    diags: &mut Vec<Diagnostic>,
) -> Option<Resolution> {
    let Some(item_seg) = segs.get(1) else {
        return Some(Resolution::Unresolved);
    };
    let scope = cx.modules.scope(module)?;
    let item_sym = interner.intern(item_seg.text(cx.src));
    let Some(entry) = scope.lookup(item_sym) else {
        // A module may share its name with an effect — the stdlib capability
        // pattern, where `mod Log` wraps `effect Log` (Log.ck), `mod Panic`
        // wraps `effect Panic`, etc. `Log::info` then anchors to the *module*
        // (modules win in `classify_head`), but `info` is an effect operation,
        // not a top-level module item. Before failing, try the same-named
        // effect's operations, so `Log::info` / `Panic::raise` resolve to the
        // op. Module items still take precedence (this is reached only when the
        // module has no such item).
        let module_sym = interner.module_data(module).name;
        if let Some(effect) = cx.effects.effect(module_sym) {
            return Some(narrow_in_effect(cx, effect, segs, interner, diags));
        }
        let module_name = interner.resolve(module_sym).to_owned();
        diags.push(not_in_namespace(
            item_seg.text(cx.src),
            "module",
            &module_name,
            item_seg.span,
        ));
        return Some(Resolution::Unresolved);
    };
    let (item, vis) = (entry.item, entry.vis);
    // Privacy: a private declaration is invisible from any *other* module.
    if module != cx.current && vis == Visibility::Private {
        let module_name = interner
            .resolve(interner.module_data(module).name)
            .to_owned();
        diags.push(private_access(
            item_seg.text(cx.src),
            &module_name,
            item_seg.span,
        ));
        return Some(Resolution::Unresolved);
    }
    // A further segment narrows into the item: only a type has members
    // (variants); anything else cannot be navigated.
    if segs.len() > 2 {
        return Some(deeper_segment(cx, item, segs, interner, diags));
    }
    Some(value_or_wrong_kind(item, item_seg, cx.src, diags))
}

/// Handle a third+ segment after `Module::X`. `X` being a type makes this a
/// `Mod::Type::Variant` cross-module variant access (`Log::LogLevel::Info`),
/// resolved the same way [`resolve_same_module_variant`] resolves the
/// same-module `LogLevel::Info` — the middle segment's privacy was already
/// checked in [`narrow_in_module`]. Otherwise the path navigates into a value,
/// which has no members → E0301 on the offending segment.
fn deeper_segment(
    cx: &PathCx,
    item: ItemRef,
    segs: &[NameToken],
    interner: &mut Interner,
    diags: &mut Vec<Diagnostic>,
) -> Resolution {
    if let ItemRef::Type(parent_id) = item {
        return resolve_module_variant(cx, parent_id, segs, interner, diags);
    }
    // `Module::Actor::slot` is handled in `narrow_in_module` before the privacy
    // gate (an actor's slots are its public runtime surface), so it never
    // reaches here.
    let seg = segs[2];
    diags.push(unresolved_head(seg.text(cx.src), seg.span));
    Resolution::Unresolved
}

/// Resolve a `Mod::Type::Variant` variant access (`segs[2]` is the variant of the
/// module-qualified `parent_id` type). Mirrors [`resolve_same_module_variant`]:
/// look the variant up in the type's [`DataInfo`], E0301 if absent, and reject a
/// stray fourth segment (variants have no nested namespace).
fn resolve_module_variant(
    cx: &PathCx,
    parent_id: TypeId,
    segs: &[NameToken],
    interner: &mut Interner,
    diags: &mut Vec<Diagnostic>,
) -> Resolution {
    let var_seg = segs[2];
    let var_text = var_seg.text(cx.src);
    let Some(vid) = lookup_variant(interner, parent_id, var_text) else {
        let parent_name = interner
            .resolve(interner.type_data(parent_id).name)
            .to_owned();
        diags.push(not_in_namespace(
            var_text,
            "data type",
            &parent_name,
            var_seg.span,
        ));
        return Resolution::Unresolved;
    };
    if segs.len() > 3 {
        let seg = segs[3];
        diags.push(unresolved_head(seg.text(cx.src), seg.span));
        return Resolution::Unresolved;
    }
    Resolution::Variant(vid)
}

/// Narrow `Effect::op`. Effects are fully public (no privacy check); the op is
/// `segs[1]`. Operation *overloads* share a name, so the first matching op is
/// the name-resolution result — selecting among overloads is a type-stage job.
fn narrow_in_effect(
    cx: &PathCx,
    effect: EffectId,
    segs: &[NameToken],
    interner: &mut Interner,
    diags: &mut Vec<Diagnostic>,
) -> Resolution {
    let Some(op_seg) = segs.get(1) else {
        return Resolution::Unresolved;
    };
    let op_sym = interner.intern(op_seg.text(cx.src));
    let found = first_op_named(cx.effects, effect, op_sym, interner);
    let Some(op) = found else {
        let effect_name = interner
            .resolve(interner.effect_data(effect).name)
            .to_owned();
        diags.push(not_in_namespace(
            op_seg.text(cx.src),
            "effect",
            &effect_name,
            op_seg.span,
        ));
        return Resolution::Unresolved;
    };
    // An operation is terminal; a further segment cannot be navigated.
    if segs.len() > 2 {
        let seg = segs[2];
        diags.push(unresolved_head(seg.text(cx.src), seg.span));
        return Resolution::Unresolved;
    }
    Resolution::Op(op)
}

/// The first operation of `effect` named `name`, if any.
fn first_op_named(
    effects: &ProjectEffectTable,
    effect: EffectId,
    name: Symbol,
    interner: &Interner,
) -> Option<OpId> {
    effects
        .operations(effect)
        .iter()
        .copied()
        .find(|&op| interner.op_data(op).name == name)
}

/// In value position a function or const is the resolution; a type (or module)
/// is a wrong-kind reference → **E0303**.
fn value_or_wrong_kind(
    item: ItemRef,
    seg: &NameToken,
    src: &str,
    diags: &mut Vec<Diagnostic>,
) -> Resolution {
    match item {
        ItemRef::Fn(_) | ItemRef::Const(_) => Resolution::Item(item),
        // a qualified path in value position. Surface it as a wrong-kind
        // reference (the four-symbol grammar deliberately does not give actors
        // a value form — actor lifetime is supervisor-driven, not call-site).
        // A `trait` name is never a value either: traits appear only in
        // `composes` clauses, generic bounds, and `is` / `is not` predicates
        // (`docs/traits.md`), never in value position.
        ItemRef::Type(_) | ItemRef::Module(_) | ItemRef::Trait(_) => {
            diags.push(wrong_kind(seg.text(src), item.kind_str(), seg.span));
            Resolution::Unresolved
        }
    }
}

// -- Diagnostics -------------------------------------------------------------

/// **E0301** — the head of a qualified path names no visible module or effect
/// (also used for a stray segment after a terminal one).
pub(crate) fn unresolved_head(name: &str, span: Span) -> Diagnostic {
    Diagnostic::error(
        "E0301",
        format!("cannot find module or effect `{name}`"),
        span,
    )
}

/// **E0301** — a segment names nothing in the module / effect it narrows.
pub(crate) fn not_in_namespace(name: &str, kind: &str, container: &str, span: Span) -> Diagnostic {
    Diagnostic::error(
        "E0301",
        format!("cannot find `{name}` in {kind} `{container}`"),
        span,
    )
}

/// **E0302** — a private declaration reached from another module. The primary
/// message is self-contained: it names the owning module *and* the remedy —
/// to call the declaration, expose it by adding it to that module's header
/// (visibility is purely structural, so the header *is* the public surface,
/// `docs/modules.md`). A secondary "declared here" label pointing into *that*
/// module's file waits for cross-file diagnostic rendering, deferred alongside
/// E0501's (`docs/impl/08-diagnostics.md`).
fn private_access(name: &str, module: &str, span: Span) -> Diagnostic {
    Diagnostic::error(
        "E0302",
        format!(
            "`{name}` is private to module `{module}` — to call it, declare \
             it in `{module}`'s header to make it public"
        ),
        span,
    )
}

/// **E0303** — a type-like reference used where a value is expected.
fn wrong_kind(name: &str, kind: &str, span: Span) -> Diagnostic {
    Diagnostic::error(
        "E0303",
        format!("expected a value, but `{name}` is a {kind}"),
        span,
    )
}

#[cfg(test)]
mod tests {
    use crate::bodies::{Resolution, ResolvedBody, ResolvedModule};
    use crate::{FileRole, ModuleFile, link_project, resolve_module_bodies};
    use ck_hir::{Interner, ItemRef};
    use ck_lex::lex;
    use ck_parser::parse;
    use ck_span::FileId;
    use ck_syntax::SyntaxNode;

    /// Link a multi-file project (effect table + module table over the whole
    /// set) and resolve the **last** file's bodies — the "caller" whose
    /// qualified paths reach the earlier files. This is the cross-module N4
    /// pipeline the harness runs, minimised to the files one test needs.
    fn resolve_project(files: &[(FileRole, &str)]) -> (ResolvedModule, Interner) {
        let trees: Vec<SyntaxNode> = files
            .iter()
            .enumerate()
            .map(|(i, (_, src))| {
                let file = FileId(u32::try_from(i).expect("test file index"));
                parse(file, lex(file, src)).tree
            })
            .collect();
        let mut interner = Interner::new();
        let effects = crate::collect_project_effects(
            trees
                .iter()
                .enumerate()
                .map(|(i, tree)| crate::ModuleSource {
                    tree,
                    src: files[i].1,
                }),
            &mut interner,
        );
        assert!(
            effects.diagnostics.is_empty(),
            "effects: {:?}",
            effects.diagnostics
        );
        let linked = link_project(
            trees.iter().enumerate().map(|(i, tree)| ModuleFile {
                tree,
                src: files[i].1,
                role: files[i].0,
            }),
            &mut interner,
        );
        assert!(
            linked.diagnostics.is_empty(),
            "link: {:?}",
            linked.diagnostics
        );
        let last = trees.len() - 1;
        let (caller_tree, caller_src) = (&trees[last], files[last].1);
        let (caller_name, _) = crate::module_name(caller_tree, caller_src, &mut interner);
        let caller = linked.modules.module(caller_name).expect("caller module");
        let scope = linked.modules.scope(caller).expect("caller scope");
        let resolved = resolve_module_bodies(
            caller_tree,
            caller_src,
            scope,
            &linked.modules,
            &effects.table,
            &mut interner,
        );
        (resolved, interner)
    }

    /// Every reference resolution in `body`, paired with its source text.
    fn refs<'a>(body: &ResolvedBody, src: &'a str) -> Vec<(&'a str, Resolution)> {
        body.resolutions
            .iter()
            .map(|(span, res)| (&src[span.start.to_usize()..span.end.to_usize()], *res))
            .collect()
    }

    #[test]
    fn qualified_path_to_unknown_module_fires_e0301() {
        // `Mod::g` — no module or effect named `Mod` is linked, so N4 reports
        // the head unresolved (the qualified-path half of E0301).
        let (out, _) = resolve_project(&[(FileRole::Impl, "mod M\nfn f() -> Int { Mod::g(1) }\n")]);
        assert_eq!(out.diagnostics.len(), 1);
        assert_eq!(out.diagnostics[0].code, "E0301");
        let rs = refs(&out.bodies[0], "mod M\nfn f() -> Int { Mod::g(1) }\n");
        assert_eq!(rs, vec![("Mod", Resolution::Unresolved)]);
    }

    #[test]
    fn same_module_data_variant_resolves_to_variant_handle() {
        // `Color::Red` — `Color` is a same-module data type. Variant
        // collection (this slice) records `Red` under its own TypeId; N4
        // returns `Resolution::Variant(red_id)` at the head span.
        let src = "mod M\n\ndata Color { Red, Green }\n\nfn f() -> Color { Color::Red }\n";
        let (out, _) = resolve_project(&[(FileRole::Impl, src)]);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        let rs = refs(&out.bodies[0], src);
        assert_eq!(rs.len(), 1, "one variant ref recorded: {rs:?}");
        assert_eq!(rs[0].0, "Color");
        assert!(
            matches!(rs[0].1, Resolution::Variant(_)),
            "variant access resolves to Resolution::Variant: {:?}",
            rs[0].1,
        );
    }

    #[test]
    fn unknown_variant_on_same_module_data_type_fires_e0301() {
        // `Color::Purple` — `Color` is a data type but `Purple` is not one
        // of its variants. The narrower diagnostic ("`Purple` not in data
        // type `Color`") wins over the generic unresolved-head form because
        // we already know the head is a data type.
        let src = "mod M\n\ndata Color { Red, Green }\n\nfn f() -> Color { Color::Purple }\n";
        let (out, _) = resolve_project(&[(FileRole::Impl, src)]);
        assert_eq!(out.diagnostics.len(), 1, "{:?}", out.diagnostics);
        assert_eq!(out.diagnostics[0].code, "E0301");
        assert!(
            out.diagnostics[0].message.contains("`Purple`")
                && out.diagnostics[0].message.contains("`Color`"),
            "diagnostic names both the missing variant and the parent: {}",
            out.diagnostics[0].message,
        );
    }

    #[test]
    fn cross_module_public_fn_resolves_to_its_handle() {
        // `Geometry` exposes `double` in its header; `App` calls it qualified.
        let header = (
            FileRole::Header,
            "mod Geometry\n\nfn double(n: Int) -> Int { n + n }\n",
        );
        let app = (
            FileRole::Impl,
            "mod App\n\nfn run() -> Int { Geometry::double(21) }\n",
        );
        let (out, _) = resolve_project(&[header, app]);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        let rs = refs(&out.bodies[0], app.1);
        assert_eq!(rs.len(), 1);
        assert_eq!(rs[0].0, "Geometry");
        assert!(matches!(rs[0].1, Resolution::Item(ItemRef::Fn(_))));
    }

    #[test]
    fn private_cross_module_access_fires_e0302() {
        // `Helpers` is a lone `.ck` (no header) → `secret` is module-private;
        // `App` reaching `Helpers::secret` is denied.
        let helpers = (FileRole::Impl, "mod Helpers\n\nfn secret() -> Int { 0 }\n");
        let app = (
            FileRole::Impl,
            "mod App\n\nfn run() -> Int { Helpers::secret() }\n",
        );
        let (out, _) = resolve_project(&[helpers, app]);
        assert_eq!(out.diagnostics.len(), 1);
        assert_eq!(out.diagnostics[0].code, "E0302");
        assert!(
            out.diagnostics[0]
                .message
                .contains("private to module `Helpers`"),
            "self-contained message names the owning module: {}",
            out.diagnostics[0].message
        );
    }

    #[test]
    fn wrong_kind_type_in_value_position_fires_e0303() {
        // `Shapes::Point` is a public type; using it as a value is wrong-kind.
        let header = (
            FileRole::Header,
            "mod Shapes\n\nrecord Point { x: Int, y: Int }\n",
        );
        let app = (
            FileRole::Impl,
            "mod App\n\nfn run() -> Int { let p = Shapes::Point; 0 }\n",
        );
        let (out, _) = resolve_project(&[header, app]);
        assert_eq!(out.diagnostics.len(), 1);
        assert_eq!(out.diagnostics[0].code, "E0303");
    }

    #[test]
    fn effect_operation_resolves_to_its_op_handle() {
        // `Log::info` — `Log` is a project effect, `info` one of its ops.
        let logging = (
            FileRole::Impl,
            "mod Logging\n\neffect Log {\n  fn info(msg: String) -> Unit\n}\n",
        );
        let app = (
            FileRole::Impl,
            "mod App\n\nfn run() -> Unit { Log::info(\"hi\") }\n",
        );
        let (out, _) = resolve_project(&[logging, app]);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        let rs = refs(&out.bodies[0], app.1);
        assert_eq!(rs.len(), 1);
        assert_eq!(rs[0].0, "Log");
        assert!(matches!(rs[0].1, Resolution::Op(_)));
    }

    #[test]
    fn unknown_operation_on_known_effect_fires_e0301() {
        let logging = (
            FileRole::Impl,
            "mod Logging\n\neffect Log {\n  fn info(msg: String) -> Unit\n}\n",
        );
        let app = (
            FileRole::Impl,
            "mod App\n\nfn run() -> Unit { Log::nope(\"hi\") }\n",
        );
        let (out, _) = resolve_project(&[logging, app]);
        assert_eq!(out.diagnostics.len(), 1);
        assert_eq!(out.diagnostics[0].code, "E0301");
    }

    #[test]
    fn effect_op_resolves_through_a_same_named_capability_module() {
        // The stdlib capability pattern: `mod Log` *wraps* `effect Log`, so the
        // head `Log` classifies as a module. `Log::info` must still reach the
        // effect operation — `narrow_in_module` falls back to the same-named
        // effect when the segment names no module item. (Regression guard for
        // the corpus `Log::info` / `Panic::raise` gap the closure exposed.)
        let logging = (
            FileRole::Impl,
            "mod Log\n\neffect Log {\n  fn info(msg: String) -> Unit\n}\n",
        );
        let app = (
            FileRole::Impl,
            "mod App\n\nfn run() -> Unit { Log::info(\"hi\") }\n",
        );
        let (out, _) = resolve_project(&[logging, app]);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        let rs = refs(&out.bodies[0], app.1);
        assert_eq!(rs.len(), 1);
        assert_eq!(rs[0].0, "Log");
        assert!(
            matches!(rs[0].1, Resolution::Op(_)),
            "`Log::info` resolves to the wrapped effect's op: {:?}",
            rs[0].1,
        );
    }

    #[test]
    fn qualified_type_in_constructor_position_resolves_to_the_type() {
        // `Shapes::Point { … }` — a record literal whose head is a *qualified*
        // type path. In value position a type is wrong-kind (E0303, the
        // `wrong_kind_type_in_value_position` test), but a constructor head
        // legitimately names a type, so it resolves to the type rather than
        // erroring. (Regression guard for the corpus `Error::OutOfMemory {}`.)
        let header = (
            FileRole::Header,
            "mod Shapes\n\nrecord Point { x: Int, y: Int }\n",
        );
        let app = (
            FileRole::Impl,
            "mod App\n\nfn run() -> Int { Shapes::Point { x: 1, y: 2 }; 0 }\n",
        );
        let (out, _) = resolve_project(&[header, app]);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        let rs = refs(&out.bodies[0], app.1);
        assert!(
            rs.iter()
                .any(|(t, r)| *t == "Shapes" && matches!(r, Resolution::Item(ItemRef::Type(_)))),
            "constructor head resolves to the cross-module type: {rs:?}",
        );
    }

    #[test]
    fn same_module_record_sharing_the_module_name_does_not_block_a_constructor_head() {
        // The §2a actor-page shape: a page declares `record Sink` (the actor's
        // own desugared state record) alongside `mod Sink`, so `Sink::Report {
        // }` — a self-qualified constructor head, e.g. a self-send's payload —
        // has a head (`Sink`) that names BOTH the enclosing module and a
        // same-module record. `classify_head` picks `SameModuleType` (records
        // take precedence over the module table), and `resolve_qualified`
        // already had the record/module fallback for this exact collision
        // (`record_head_module_fallback`) — but `resolve_constructor_path` only
        // checked for `HeadKind::Module` directly and fell straight to the
        // VALUE-position path otherwise, so a legitimate constructor head
        // mis-fired E0303 ("expected a value, but `Report` is a type"). T7,
        // 2026-08-11 — regression guard.
        let app = (
            FileRole::Impl,
            "mod Sink\n\nrecord Sink { id: Int }\nrecord Report {}\n\nfn make() -> Report { \
             Sink::Report {} }\n",
        );
        let (out, _) = resolve_project(&[app]);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        let rs = refs(&out.bodies[0], app.1);
        assert!(
            rs.iter()
                .any(|(t, r)| *t == "Sink" && matches!(r, Resolution::Item(ItemRef::Type(_)))),
            "constructor head resolves to the same-module type: {rs:?}",
        );
    }

    #[test]
    fn qualified_constructor_head_on_a_type_in_value_position_still_fires_e0303() {
        // The constructor relaxation is scoped to *record-literal heads*: a
        // qualified type used as a bare value (no `{ … }`) is still wrong-kind
        // (E0303). This guards that `resolve_constructor_path` did not loosen
        // the value-position rule `resolve_qualified` enforces.
        let header = (
            FileRole::Header,
            "mod Shapes\n\nrecord Point { x: Int, y: Int }\n",
        );
        let app = (
            FileRole::Impl,
            "mod App\n\nfn run() -> Int { let p = Shapes::Point; 0 }\n",
        );
        let (out, _) = resolve_project(&[header, app]);
        assert_eq!(out.diagnostics.len(), 1, "{:?}", out.diagnostics);
        assert_eq!(out.diagnostics[0].code, "E0303");
    }
}
