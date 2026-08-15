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
//! fold** ([`fold_closure_consts`]): every `const` initializer the compiler can
//! settle to a number, settled once per compile — same family, one file, for
//! the same reason the two size surfaces share it.

use std::collections::{HashMap, HashSet};

use ck_codegen::MemTypes;
use ck_hir::{
    Body as HirBody, ConstId, ExprId as HirExprId, ExprKind as HirExprKind, FnId, Interner,
    ItemRef, LeafRepr, Lit, ModuleScope, Resolution, Symbol,
};
use ck_load::LoadedProject;
use ck_lower::ConstFacts;
use ck_lower::floor_ir::{self, ConstVal, ExprKind};
use ck_resolve::{LinkedProject, ProjectEffectTable, lower_body, resolve_module_bodies};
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
// immediates (`ck_lower::ConstFacts`, consumed by `lower_const_ref`). The
// folded frame is deliberately small and exact:
//
// - `Int` / `Bool` literals (parsed by `ck_lower`'s ONE literal readers — the
//   same law a body literal folds by);
// - references to other consts, same- or cross-module (the initializer's
//   resolved body already carries every reference's `Resolution`);
// - the integer operators `+ - * / %` (in HIR an operator is its data-last
//   `MethodCall` desugar), evaluated with CHECKED arithmetic — an overflow, a
//   division by zero, or a reference cycle does not fold.
//
// Anything outside that frame simply does not land in the table, and a
// REFERENCE to it refuses at lowering with the spanned
// `LowerError::ConstUnfoldable` — never a guessed value. An unreferenced
// unfoldable const stays what it always was: declared, unread, emitting
// nothing.

/// Fold every foldable `const` in the loaded closure (built once per compile
/// in `analyze_closure`, the chokepoint every emit path funnels through).
pub(crate) fn fold_closure_consts(
    loaded: &LoadedProject,
    linked: &LinkedProject,
    effects: &ProjectEffectTable,
    interner: &mut Interner,
) -> ConstFacts {
    // Phase 1 — collect each const initializer's owned HIR (the same
    // `ck_resolve::lower_body` projection a fn body rides) plus its file's
    // source text, keyed by `ConstId`. Modules without a `const` skip body
    // resolution entirely.
    let mut inits: HashMap<ConstId, (HirBody, usize, DeclaredShape)> = HashMap::new();
    let mut srcs: Vec<&str> = Vec::new();
    for f in loaded.module_files() {
        let has_const = child_nodes(&f.tree)
            .any(|n| matches!(DeclHead::from_node(n), Some(DeclHead::Const(_))));
        if !has_const {
            continue;
        }
        let Some(module) = f
            .module_name()
            .and_then(|m| linked.modules.module(interner.intern(m)))
        else {
            continue;
        };
        let Some(scope) = linked.modules.scope(module) else {
            continue;
        };
        let resolved =
            resolve_module_bodies(&f.tree, &f.src, scope, &linked.modules, effects, interner);
        let file = srcs.len();
        srcs.push(&f.src);
        for node in child_nodes(&f.tree) {
            let Some(DeclHead::Const(c)) = DeclHead::from_node(node) else {
                continue;
            };
            let Some(tok) = c.name() else { continue };
            let sym = interner.intern(tok.text(&f.src));
            let Some(ItemRef::Const(id)) = scope.lookup(sym).map(|e| e.item) else {
                continue;
            };
            let Some(&idx) = resolved.bodies_by_const.get(&id) else {
                continue;
            };
            let Some(value) = c.value() else { continue };
            // The declared ascription bounds the fold (Law 4: declared ==
            // actual): a const outside the scalar frame does not fold, and a
            // folded value must FIT its declared repr or the fold refuses.
            let Some(shape) = c
                .ty()
                .and_then(|t| ascription_text(&f.src, t.node().span))
                .and_then(declared_shape)
            else {
                continue;
            };
            let hir = lower_body(value, &resolved.bodies[idx], &f.src, interner);
            inits.insert(id, (hir, file, shape));
        }
    }
    // Phase 2 — evaluate every collected initializer, memoized. A cycle is
    // caught by the per-root visiting set and the whole cycle stays unfolded.
    let ops = OpSyms::intern(interner);
    let cx = EvalCx {
        inits: &inits,
        srcs: &srcs,
        ops: &ops,
    };
    let mut memo: HashMap<ConstId, Option<ConstVal>> = HashMap::new();
    let mut facts = ConstFacts::default();
    for &id in inits.keys() {
        let mut visiting = HashSet::new();
        if let Some(v) = eval_const(id, &cx, &mut memo, &mut visiting) {
            facts.insert(id, v);
        }
    }
    facts
}

/// The interned operator-method names the HIR desugar spells `+ - * / %` as
/// (`Operators.ck`: `trait.add(a, b)` et al.).
struct OpSyms {
    add: Symbol,
    sub: Symbol,
    mul: Symbol,
    div: Symbol,
    rem: Symbol,
}

impl OpSyms {
    fn intern(interner: &mut Interner) -> Self {
        Self {
            add: interner.intern("add"),
            sub: interner.intern("sub"),
            mul: interner.intern("mul"),
            div: interner.intern("div"),
            rem: interner.intern("rem"),
        }
    }
}

/// The shared, immutable const-evaluation inputs.
struct EvalCx<'a> {
    inits: &'a HashMap<ConstId, (HirBody, usize, DeclaredShape)>,
    srcs: &'a [&'a str],
    ops: &'a OpSyms,
}

/// The folded value of const `id`, memoized. `None` — no initializer
/// collected, an unfoldable form, a cycle, or overflowing arithmetic.
fn eval_const(
    id: ConstId,
    cx: &EvalCx<'_>,
    memo: &mut HashMap<ConstId, Option<ConstVal>>,
    visiting: &mut HashSet<ConstId>,
) -> Option<ConstVal> {
    if let Some(v) = memo.get(&id) {
        return v.clone();
    }
    if !visiting.insert(id) {
        return None; // a reference cycle — nothing to fold
    }
    let result = cx.inits.get(&id).and_then(|(body, file, shape)| {
        let v = eval_expr(body, body.root(), cx.srcs[*file], cx, memo, visiting)?;
        shape.admit(v)
    });
    visiting.remove(&id);
    memo.insert(id, result.clone());
    result
}

/// Evaluate one initializer expression node. Every arm is exact or `None`.
fn eval_expr(
    body: &HirBody,
    id: HirExprId,
    src: &str,
    cx: &EvalCx<'_>,
    memo: &mut HashMap<ConstId, Option<ConstVal>>,
    visiting: &mut HashSet<ConstId>,
) -> Option<ConstVal> {
    let node = body.expr(id);
    match &node.kind {
        HirExprKind::Lit(Lit::Int) => {
            ck_lower::read_int_literal(src, node.span)
                .ok()
                .map(|bits| ConstVal::Int {
                    bits,
                    ty: LeafRepr::word_int(),
                })
        }
        HirExprKind::Lit(Lit::Bool) => ck_lower::read_bool_literal(src, node.span)
            .ok()
            .map(|b| ConstVal::Bool(b != 0)),
        HirExprKind::Ref(Resolution::Item(ItemRef::Const(other))) => {
            eval_const(*other, cx, memo, visiting)
        }
        // An operator's data-last `MethodCall` desugar: receiver = RHS,
        // `args[0]` = LHS (`Operators.ck`, `ck_resolve::lower::operators`).
        HirExprKind::MethodCall {
            receiver,
            method,
            args,
            ..
        } if args.len() == 1 => {
            let lhs = int_word(&eval_expr(body, args[0], src, cx, memo, visiting)?)?;
            let rhs = int_word(&eval_expr(body, *receiver, src, cx, memo, visiting)?)?;
            let bits = if *method == cx.ops.add {
                lhs.checked_add(rhs)
            } else if *method == cx.ops.sub {
                lhs.checked_sub(rhs)
            } else if *method == cx.ops.mul {
                lhs.checked_mul(rhs)
            } else if *method == cx.ops.div {
                lhs.checked_div(rhs)
            } else if *method == cx.ops.rem {
                lhs.checked_rem(rhs)
            } else {
                None
            }?;
            Some(ConstVal::Int {
                bits,
                ty: LeafRepr::word_int(),
            })
        }
        _ => None,
    }
}

/// The `i64` word of a folded `Int`, or `None` for any other shape.
fn int_word(v: &ConstVal) -> Option<i64> {
    match v {
        ConstVal::Int { bits, .. } => Some(*bits),
        _ => None,
    }
}

/// The declared-ascription frame the fold admits — a scalar leaf whose values
/// the fold can carry exactly. Anything else (String, records, generics,
/// floats for now) keeps the const out of the table.
#[derive(Clone, Copy, Debug)]
enum DeclaredShape {
    /// `Bool` — the value must fold to a `Bool`.
    Bool,
    /// An integer leaf at its declared repr; the folded value must FIT it.
    Int(LeafRepr),
}

impl DeclaredShape {
    /// Admit a folded value against the declaration (Law 4, both directions):
    /// a `Bool` const takes exactly a `Bool`; an int const takes an `Int`
    /// whose value fits the declared repr, RETAGGED to that repr so the
    /// immediate emits at its true machine width (`21::<u8>`'s law). A value
    /// outside the declared range refuses the whole fold.
    fn admit(self, v: ConstVal) -> Option<ConstVal> {
        match (self, v) {
            (Self::Bool, ConstVal::Bool(b)) => Some(ConstVal::Bool(b)),
            (Self::Int(ty), ConstVal::Int { bits, .. }) => {
                fits(bits, ty).then_some(ConstVal::Int { bits, ty })
            }
            _ => None,
        }
    }
}

/// Whether `bits` fits the declared integer repr — the literal-range law.
fn fits(bits: i64, ty: LeafRepr) -> bool {
    if ty.size >= 64 {
        // The 64-bit class: every i64 word fits `i64`; an unsigned 64-bit
        // declaration admits the non-negative half the i64 word can spell.
        return ty.signed || bits >= 0;
    }
    let span = 1i64 << ty.size;
    if ty.signed {
        let half = span / 2;
        bits >= -half && bits < half
    } else {
        bits >= 0 && bits < span
    }
}

/// The ascription's source text, trimmed — the closed name set
/// [`declared_shape`] matches. `None` for an unreadable span.
fn ascription_text(src: &str, span: Span) -> Option<&str> {
    src.get(span.start.to_usize()..span.end.to_usize())
        .map(str::trim)
}

/// The [`DeclaredShape`] a spelled ascription denotes — the closed scalar set,
/// matched on the exact spelling (`Types.ck`'s `Int`/`usize` aliases included).
/// `None` = outside the folded frame.
fn declared_shape(text: &str) -> Option<DeclaredShape> {
    Some(match text {
        "Bool" => DeclaredShape::Bool,
        "Int" | "i64" => DeclaredShape::Int(LeafRepr::word_int()),
        "u64" | "usize" => DeclaredShape::Int(LeafRepr::unsigned_word(64)),
        "u8" | "byte" => DeclaredShape::Int(LeafRepr::unsigned_word(8)),
        "u16" => DeclaredShape::Int(LeafRepr::unsigned_word(16)),
        "u32" => DeclaredShape::Int(LeafRepr::unsigned_word(32)),
        "i8" => DeclaredShape::Int(signed_word(8)),
        "i16" => DeclaredShape::Int(signed_word(16)),
        "i32" => DeclaredShape::Int(signed_word(32)),
        _ => return None,
    })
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
