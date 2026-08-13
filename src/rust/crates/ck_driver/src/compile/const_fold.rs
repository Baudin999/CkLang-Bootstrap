//! The **compile-time scalar folds** — every Floor IR node the driver settles
//! to a number so codegen can bake an `iconst` and emit nothing.
//!
//! `plan_sizes.md` §1.1 collapses the size law to one line —
//! `fn sizeof<T>() -> usize = T.size` — so the ambient `sizeof::<T>()` call and
//! a type's attribute read `T.size` are **two surfaces of one query**, not two
//! features. They live in one file for that reason: both lift `T` through the
//! same lift, both fold through the same `ck_types::type_size`, and both refuse
//! an unbounded `T` in the same words. A second size computation growing beside
//! the first is the failure this file exists to make visibly hard.
//!
//! Split out of [`super::fn_main`] to keep that file under the R3 `LoC` cap and
//! its `collect_mem_types` under R4's.

use ck_codegen::MemTypes;
use ck_hir::{FnId, Interner, ItemRef, ModuleScope, Resolution};
use ck_lower::floor_ir::{self, ExprKind};
use ck_span::Span;
use ck_types::FieldTypeTable;

use super::CompileError;

/// The layout facts a fold reads: the interner (mutable — the bare-name lift
/// pins arity defaults), the record / variant field types the record-layout law
/// folds over, and the canonical `List` id.
type LayoutInputs<'a> = (
    &'a mut Interner,
    &'a FieldTypeTable,
    &'a ck_types::PayloadTypeTable,
    Option<ck_hir::TypeId>,
);

/// Where the fold is happening: the emitting body's stamp (`Some(fn_id)` for a
/// monomorphized LC6 copy, `None` for a plain / entry body) and the module path
/// a refusal renders against.
type Site<'a> = (Option<FnId>, &'a std::path::Path);

/// Fold `expr` if it is a compile-time query site, returning whether it was one
/// (a `true` means the caller must not fall through to the machine-op width
/// path — a size query names no `store`/`load` leaf).
///
/// Runs on EVERY collected body (entry + same-module + cross-module targets),
/// so a query in any emitted fn is folded and never reaches codegen as a call
/// to the `Prelude::sizeof` placeholder or as a read off a receiver that has no
/// runtime value.
///
/// # Errors
/// [`CompileError::FrontEnd`] when the queried type has no static bound — for
/// either surface. A footprint the compiler cannot discharge is a
/// **diagnostic**, never a reported number (`CLAUDE.md` §1 rule 1).
pub(super) fn try_fold(
    node: (&floor_ir::Body, &floor_ir::Expr),
    source: (&ck_syntax::SyntaxNode, &str, &ModuleScope),
    layout_inputs: LayoutInputs<'_>,
    site: Site<'_>,
    mem: &mut MemTypes,
) -> Result<bool, CompileError> {
    let (body, expr) = node;
    match &expr.kind {
        ExprKind::FieldAccess {
            receiver,
            field_name,
        } => {
            fold_type_attr(
                body,
                (*receiver, *field_name, expr.span),
                source.2,
                layout_inputs,
                site,
                mem,
            )?;
            Ok(true)
        }
        ExprKind::Call { callee, .. } => {
            let callee_span = body.expr(*callee).span;
            if !is_sizeof_callee(source.1, callee_span) {
                return Ok(false);
            }
            fold_sizeof(callee_span, source, layout_inputs, site, mem)?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

/// Fold the ambient `sizeof::<T>()` (owner, 2026-07-22): settle `T`'s byte
/// footprint through the one record-layout law and record it for codegen.
///
/// The fold reaches `List` by its **canonical `TypeId`** (`Interner::list_id`),
/// not `scope.lookup(intern("List"))` (values-determinism, rule V6b). An app
/// module imports nothing — a cross-unit type binds through the project-global
/// roster — so a per-module scope lookup for a stdlib type always misses, and a
/// miss here would silently drop the `sizeof::<List<…>>` fold instead of
/// failing. That same shape in `list_literal_nominal` cost the language
/// compile-time size determinism on every list literal.
fn fold_sizeof(
    callee_span: Span,
    source: (&ck_syntax::SyntaxNode, &str, &ModuleScope),
    layout_inputs: LayoutInputs<'_>,
    site: Site<'_>,
    mem: &mut MemTypes,
) -> Result<(), CompileError> {
    let (tree, src, scope) = source;
    let (interner, field_types, payloads, list_id) = layout_inputs;
    let (stamp, path) = site;
    let Some(ty) = ck_types::read_call_turbofish_type(tree, callee_span, src, scope, interner)
    else {
        return Ok(());
    };
    let layout = ck_types::InternerLayout::new(interner, field_types, payloads, list_id);
    let footprint = ck_types::type_size(&ty, &layout);
    if !footprint.unbounded.is_empty() {
        let ty_str = ck_types::display(&ty, interner).to_string();
        return Err(unbounded_refusal(
            &format!("sizeof::<{ty_str}>()"),
            &ty_str,
            path,
        ));
    }
    let bytes = i64::try_from(footprint.bounded_bytes).unwrap_or(i64::MAX);
    mem.insert_const_fold(callee_span, stamp, bytes);
    Ok(())
}

/// Fold one `T.<attr>` access — `plan_sizes.md` §1.3's type-attribute record —
/// or leave the node alone when its receiver is not a type name (an ordinary
/// `record.field` read).
///
/// The value comes from `ck_types::fold_type_attr`, the one law that also backs
/// the type stage's field lookup, over a `T` lifted by `ck_types::bare_nominal_ty`
/// — the SAME lift the `sizeof` turbofish goes through, so the two surfaces hand
/// `type_size` the identical `Ty`. Building a `Ty::nominal` here instead is what
/// made a `data` head (opaque as a bare nominal, sizeable as its variant union)
/// diverge from `sizeof` during this slice.
fn fold_type_attr(
    body: &floor_ir::Body,
    access: (floor_ir::ExprId, ck_hir::Symbol, Span),
    scope: &ModuleScope,
    layout_inputs: LayoutInputs<'_>,
    site: Site<'_>,
    mem: &mut MemTypes,
) -> Result<(), CompileError> {
    let (receiver, field_name, span) = access;
    let (interner, field_types, payloads, list_id) = layout_inputs;
    let (stamp, path) = site;
    // Keyed on the receiver's resolution SHAPE — a reference the resolver bound
    // to a type — exactly as the type stage keyed its half. Never a name.
    let ExprKind::Ref(Resolution::Item(ItemRef::Type(id))) = body.expr(receiver).kind else {
        return Ok(());
    };
    let Some((attr, _)) = ck_types::read_type_attr(id, field_name, interner) else {
        // No such attribute — the type stage already fired E0718; nothing to
        // fold, and nothing new to say.
        return Ok(());
    };
    // Held first: the lift needs `&mut Interner`, the layout borrows it shared.
    let ty = ck_types::bare_nominal_ty(id, scope, interner);
    let layout = ck_types::InternerLayout::new(interner, field_types, payloads, list_id);
    match ck_types::fold_type_attr(attr, (id, &ty), interner, &layout) {
        Ok(value) => {
            mem.insert_const_fold(span, stamp, value);
            Ok(())
        }
        Err(ck_types::AttrFoldError::Unbounded(_)) => {
            let ty_str = interner.resolve(interner.type_data(id).name).to_owned();
            Err(unbounded_refusal(&format!("{ty_str}.size"), &ty_str, path))
        }
        // Unreachable through `read_type_attr`, which admits a declared-only
        // attribute exactly when the block exists; restated, never guessed.
        Err(ck_types::AttrFoldError::NotDeclared) => Ok(()),
    }
}

/// The one refusal both surfaces give an unbounded `T`, so the two can never
/// drift into telling the author different stories about the same type.
/// `query` is how the author spelled it; `ty_str` names the type itself.
fn unbounded_refusal(query: &str, ty_str: &str, path: &std::path::Path) -> CompileError {
    CompileError::FrontEnd(format!(
        "ckc: `{query}` has no static size — `{ty_str}` is unbounded (a bare `String` or \
         un-`N`'d collection); a compile-time size query needs a bounded type ({})",
        crate::load::display_path(path),
    ))
}

/// Whether the turbofished callee at `callee_span` is the ambient `sizeof`
/// builtin — its final path segment, with the turbofish dropped, is `sizeof`
/// (the `store_or_load_op` scope-guard pattern; a bare `sizeof` has no module
/// qualifier, so the segment IS the whole callee).
fn is_sizeof_callee(src: &str, callee_span: Span) -> bool {
    let Some(text) = src.get(callee_span.start.to_usize()..callee_span.end.to_usize()) else {
        return false;
    };
    let head = text.split("::<").next().unwrap_or(text);
    head.rsplit("::").next().unwrap_or("").trim() == "sizeof"
}
