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
//!
//! Since T4 this file also holds the fold's third surface, the **module-const
//! admission** ([`fold_closure_consts`]): every folded `const` checked against
//! its declared ascription and retagged to that repr, once per compile — same
//! family, one file, for the same reason the two size surfaces share it. The
//! VALUE it admits is not computed here; it comes from the one module-const
//! evaluator, `ck_resolve::const_values`, which runs inside linking so a size
//! slot, a `while<…>` bound and this immediate all read one number.

use ck_codegen::MemTypes;
use ck_hir::{ConstScalar, FnId, Interner, ItemRef, LeafRepr, ModuleScope, Resolution};
use ck_load::LoadedProject;
use ck_lower::ConstFacts;
use ck_lower::floor_ir::{self, ConstVal, ExprKind};
use ck_resolve::LinkedProject;
use ck_span::Span;
use ck_syntax::{DeclHead, child_nodes};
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

// ── The module-const fold (T4) ───────────────────────────────────────────────
//
// Law 1: a module `const` IS a compile-time value, so its references lower to
// immediates (`ck_lower::ConstFacts`, consumed by `lower_const_ref`).
//
// The VALUE is not computed here. It is computed once per closure, inside
// linking, by `ck_resolve`'s module-const fold — the one evaluator — and read
// back off the interner's `ConstScalar` registry. That placement is what lets
// the same number serve a size slot (`List<byte, WINDOW>`), a `while<…>` bound
// and this immediate without three passes disagreeing about one const. The
// folded frame, and what "not folded" means, is documented there.
//
// What remains here is the half that is genuinely codegen's: ADMITTING each
// value against its declared ascription (Law 4, both directions) and retagging
// it to that repr, so the immediate emits at its true machine width. A value
// that does not fit simply does not land in the table, and a REFERENCE to it
// refuses at lowering with the spanned `LowerError::ConstUnfoldable` — never a
// truncated value. An unreferenced unfoldable const stays what it always was:
// declared, unread, emitting nothing.

/// Admit every folded `const` in the loaded closure against its declaration
/// (built once per compile in `analyze_closure`, the chokepoint every emit path
/// funnels through).
pub(crate) fn fold_closure_consts(
    loaded: &LoadedProject,
    linked: &LinkedProject,
    interner: &mut Interner,
) -> ConstFacts {
    let mut facts = ConstFacts::default();
    for f in loaded.module_files() {
        let Some(module) = f
            .module_name()
            .and_then(|m| linked.modules.module(interner.intern(m)))
        else {
            continue;
        };
        let Some(scope) = linked.modules.scope(module) else {
            continue;
        };
        for node in child_nodes(&f.tree) {
            let Some(DeclHead::Const(c)) = DeclHead::from_node(node) else {
                continue;
            };
            let Some(tok) = c.name() else { continue };
            let sym = interner.intern(tok.text(&f.src));
            let Some(ItemRef::Const(id)) = scope.lookup(sym).map(|e| e.item) else {
                continue;
            };
            // The declared ascription bounds the fold (Law 4: declared ==
            // actual): a const outside the scalar frame does not fold, and a
            // folded value must FIT its declared repr or the fold refuses.
            let Some(text) = c.ty().and_then(|t| ascription_text(&f.src, t.node().span)) else {
                continue;
            };
            admit_record_fields(loaded, (id, text), scope, interner, &mut facts);
            let Some(shape) = declared_shape(text, scope, interner) else {
                continue;
            };
            let Some(value) = interner.const_value(id).and_then(|v| shape.admit(v)) else {
                continue;
            };
            facts.insert(id, value);
        }
    }
    facts
}

/// Admit each folded field of a const RECORD (`const measured: Sizes =
/// Sizes { myfile: 68 }`) against the field's declared type in the record's
/// declaration, by the same [`declared_shape`] law a scalar const takes. The
/// value is the one `ck_resolve` fold's ([`Interner::const_field`]); a field
/// that did not fold, or does not fit, stays out and a read of it refuses.
fn admit_record_fields(
    loaded: &LoadedProject,
    (id, ascription): (ck_hir::ConstId, &str),
    scope: &ModuleScope,
    interner: &mut Interner,
    facts: &mut ConstFacts,
) {
    let record = ascription.rsplit("::").next().unwrap_or(ascription);
    let fields: Vec<(String, String)> = loaded
        .module_files()
        .flat_map(|f| child_nodes(&f.tree).map(move |n| (f, n)))
        .find_map(|(f, n)| match DeclHead::from_node(n) {
            Some(DeclHead::Record(r)) if r.name()?.text(&f.src) == record => Some(
                r.fields()
                    .filter_map(|field| {
                        let ty = ascription_text(&f.src, field.ty()?.node().span)?;
                        Some((field.name()?.text(&f.src).to_owned(), ty.to_owned()))
                    })
                    .collect(),
            ),
            _ => None,
        })
        .unwrap_or_default();
    for (name, ty) in fields {
        let field = interner.intern(&name);
        let Some(shape) = declared_shape(&ty, scope, interner) else {
            continue;
        };
        if let Some(value) = interner.const_field(id, field).and_then(|v| shape.admit(v)) {
            facts.insert_field(id, field, value);
        }
    }
}

/// The declared-ascription frame the fold admits — a leaf whose values the fold
/// can carry exactly. Anything else (records, generics, floats for now) keeps
/// the const out of the table.
#[derive(Clone, Copy, Debug)]
enum DeclaredShape {
    /// `Bool` — the value must fold to a `Bool`.
    Bool,
    /// An integer leaf at its declared repr; the folded value must FIT it.
    Int(LeafRepr),
    /// `String`, at any declared width — the value must fold to a `String`.
    /// Unlike the integer arm there is nothing to retag and nothing to
    /// range-check: a `String` immediate is the same two words of rodata at
    /// every width (`plan_values_02.md` §4a, `(position: I64, len: I64)`), and
    /// the declared `<N>` bounds the SLOT a consumer copies into, which the
    /// type stage already refuses — `const tag: String<2> = "abcdef"` is
    /// **E0702** at check time and never reaches this fold (measured). A second
    /// width law spelled here could only turn that diagnostic into a silent
    /// `ConstUnfoldable` at the reference.
    Str,
}

impl DeclaredShape {
    /// Admit a folded value against the declaration (Law 4, both directions):
    /// a `Bool` const takes exactly a `Bool`; an int const takes an `Int`
    /// whose value fits the declared repr, RETAGGED to that repr so the
    /// immediate emits at its true machine width (`21::<u8>`'s law); a
    /// `String` const takes a `String` as-is. A value outside the declared
    /// range refuses the whole fold.
    ///
    /// **The mismatched pairs are spelled out and there is no `_` arm**, which
    /// is load-bearing rather than tidy. A wildcard here reads a value form
    /// nobody has written a pair for as "declared != actual" and returns
    /// `None`, and `None` is indistinguishable from "the driver could not fold
    /// this" — so the next [`ConstScalar`] or [`DeclaredShape`] added without
    /// its match line would compile clean and turn every reference to that kind
    /// of const into a silent [`ck_lower::LowerError::ConstUnfoldable`], which
    /// is exactly the shape of the `String` gap this arm set was widened to
    /// close. Exhaustive, it is a compile error instead.
    fn admit(self, v: ConstScalar) -> Option<ConstVal> {
        match (self, v) {
            (Self::Bool, ConstScalar::Bool(b)) => Some(ConstVal::Bool(b)),
            (Self::Int(ty), ConstScalar::Int(bits)) => ty
                .holds_int(i128::from(bits))
                .then_some(ConstVal::Int { bits, ty }),
            (Self::Str, ConstScalar::Str(text)) => Some(ConstVal::Str(text)),
            // Declared != actual — the fold refuses rather than reinterpreting.
            (Self::Bool, ConstScalar::Int(_) | ConstScalar::Str(_))
            | (Self::Int(_), ConstScalar::Bool(_) | ConstScalar::Str(_))
            | (Self::Str, ConstScalar::Int(_) | ConstScalar::Bool(_)) => None,
        }
    }
}

/// The ascription's source text, trimmed — the closed name set
/// [`declared_shape`] matches. `None` for an unreadable span.
fn ascription_text(src: &str, span: Span) -> Option<&str> {
    src.get(span.start.to_usize()..span.end.to_usize())
        .map(str::trim)
}

/// The [`DeclaredShape`] a spelled ascription denotes. `None` = outside the
/// folded frame.
///
/// Two different questions, answered two different ways, and the difference is
/// rule V6's:
///
/// - a **scalar leaf** is matched on its exact spelling (`Types.ck`'s
///   `Int`/`usize` aliases included), because a leaf spelling IS the thing —
///   `u8` names a machine repr, not a declared type with an identity;
/// - **`String`** is a declared stdlib type and so is recognized by its
///   canonical [`ck_hir::TypeId`] ([`Interner::string_id`]), never by a
///   `== "String"` name probe. [`string_ascription`] does that resolution.
fn declared_shape(
    text: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Option<DeclaredShape> {
    if string_ascription(text, scope, interner) {
        return Some(DeclaredShape::Str);
    }
    Some(match text {
        "Bool" => DeclaredShape::Bool,
        "Int" | "i64" => DeclaredShape::Int(LeafRepr::word_int()),
        "u64" | "usize" => DeclaredShape::Int(LeafRepr::unsigned_word(64)),
        // `Types.ck`: `type Size = u16`, the bound on every collection.
        "Size" | "u16" => DeclaredShape::Int(LeafRepr::unsigned_word(16)),
        "u8" | "byte" => DeclaredShape::Int(LeafRepr::unsigned_word(8)),
        "u32" => DeclaredShape::Int(LeafRepr::unsigned_word(32)),
        "i8" => DeclaredShape::Int(signed_word(8)),
        "i16" => DeclaredShape::Int(signed_word(16)),
        "i32" => DeclaredShape::Int(signed_word(32)),
        _ => return None,
    })
}

/// Whether the ascription's HEAD resolves to the canonical `String` type
/// (rule V6: a stdlib type is recognized by its [`ck_hir::TypeId`], never by
/// its name). The head is the spelling before any generic arguments, so
/// `String` and `String<64>` both land here — the width names the SLOT's
/// capacity and every capacity carries the same two-word immediate, so all of
/// them denote the one [`DeclaredShape::Str`].
///
/// The head resolves by the same precedence `ck_types::lift`'s named-type
/// resolver applies: module scope first, then the **project-global nominal
/// roster**. The roster fallback is not optional here — an app module imports
/// nothing, so a per-module scope lookup for a stdlib type always misses, which
/// is the exact shape that once silently dropped the `sizeof::<List<…>>` fold
/// (see [`fold_sizeof`]). A miss here would silently drop every `String` const.
fn string_ascription(text: &str, scope: &ModuleScope, interner: &mut Interner) -> bool {
    let head = text.split('<').next().unwrap_or(text).trim();
    let sym = interner.intern(head);
    let scoped = match scope.lookup(sym).map(|e| e.item) {
        Some(ItemRef::Type(id)) => Some(id),
        _ => None,
    };
    let resolved = scoped.or_else(|| interner.nominal_id(sym));
    resolved.is_some() && resolved == interner.string_id()
}

/// A signed integer word of `size` bits — the signed twin of
/// [`LeafRepr::unsigned_word`], spelled here because the shape has no named
/// constructor upstream.
const fn signed_word(size: u64) -> LeafRepr {
    LeafRepr {
        size,
        signed: true,
        float: false,
    }
}
