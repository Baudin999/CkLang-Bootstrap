//! The **module-`const` fold** — the one evaluator that settles a `const`
//! initializer to a compile-time scalar, run over the whole linked closure by
//! [`link_project`](crate::link_project) and recorded in the interner's
//! [`ConstScalar`] registry (`ck_hir::const_scalar`).
//!
//! It lives HERE, inside linking, for one reason: linking is the pass every
//! harness funnels through — the on-disk driver, `ckc check`, the single-file
//! front end, and the `.cktest` fixture pipeline all call `link_project` and
//! none of them can skip it. A fold hung off any later stage would be a fact
//! one entry point had and another did not, and the two would answer the same
//! question differently. By the time linking returns, every module scope
//! exists, so a const may reference a const declared in any file of the
//! closure, in any order.
//!
//! # The frame
//!
//! Deliberately small and exact — the same closed set the reference-lowering
//! immediate has always admitted:
//!
//! - `Int`, `Bool` and `String` literals;
//! - references to other consts, same-module (`W`) or qualified (`Widths::W`);
//! - parentheses;
//! - the integer operators `+ - * / %` and the prefix negation `-x`, each
//!   through the one exact integer fold (`ck_hir::fold_int`) AT THE CONST'S
//!   DECLARED SCALAR: `const B: u8 = 200 + 100 - 100` does not fold, because
//!   its first step has no `u8` answer, exactly as the program's own `u8`
//!   arithmetic would refuse it. A field of a const record folds at the
//!   field's declared scalar the same way ([`record_field_decls`]). An overflow, a division by zero, or a
//!   reference cycle does not fold (owner ruling 2026-09-29, "`-1` is as
//!   known as `258`").
//!
//! A `String` folds to its DECODED bytes, read by `ck_hir::decode_str_literal`
//! — the one escape table the lexer, the checker's measure and body lowering
//! all share, so the bytes this table carries are the bytes codegen emits. It
//! is the only non-number in the frame, and it is here because
//! `const name: String = "…"` in `project.ck` is the most common `const` the
//! language has; its immediate is two words of rodata, which is a thing the
//! compiler computes from source exactly as a scalar is.
//!
//! Anything outside the frame (a comparison, a call, a list) simply does not
//! land in the table. A reader treats absence as *"not a compile-time value"*
//! and refuses with a spanned error — never a guessed value.
//!
//! The frame has a **second entry point** and no second evaluator:
//! [`fold_generic_value_expr`] settles a type-level value expression
//! (`List<byte, 64 * 2>`, `Slot<PAGE + 1>`) through the same [`arith_method`] /
//! [`fold_step`] / [`read_int_text`] core. A `GenericValueExpr` tree is just
//! the parser's other shape for this same closed arithmetic; only the leaf's
//! name lookup differs, and only because by the time a type slot is read the
//! initializer fold has already run and the answer is in the registry.
//!
//! **No operator glyph is matched in Rust.** `+` reaches its method name
//! through [`ck_parser::standard_operator_table`], exactly as
//! [`crate::lower::operators`] desugars it — the compiler knows no operator
//! (`plan_operators.md` §3/§4); only the closed set of METHOD names the
//! arithmetic fold can carry is spelled here.
//!
//! # What a fold is worth
//!
//! Law 1: *every size, offset, capacity and location is a number the compiler
//! computes from source*. This table is what lets a size be SPELLED by the
//! `const` that derives it — `List<byte, WINDOW>` where
//! `const WINDOW: Int = (PAGE - 1) + LEXEME`, and `while<MAX_FILES>` — instead
//! of the derivation being written as a comment beside a literal repeated by
//! hand. Two places holding one number is the drift this language exists to
//! abolish.

use std::collections::{HashMap, HashSet};

use ck_hir::{
    Arity, ConstId, ConstScalar, IntOp, Interner, ItemRef, LeafRepr, ModuleId, ModuleScope,
};
use ck_parser::Desugar;
use ck_syntax::{DeclHead, SyntaxChild, SyntaxKind, SyntaxNode, child_nodes};

use crate::ProjectModuleTable;

/// One `const` declaration's foldable text: the initializer node, the source it
/// spans, the module whose scope its references resolve against, and the
/// scalar its arithmetic runs at.
struct Init<'a> {
    value: &'a SyntaxNode,
    src: &'a str,
    module: ModuleId,
    repr: LeafRepr,
    /// The declared type's last path segment, the record a record const
    /// names (`Sizes` in `const measured: Sizes::Sizes = …`).
    ty_name: Option<&'a str>,
    /// For a record const, each field's declared scalar, the repr its
    /// initializer folds at ([`record_field_decls`]).
    field_reprs: HashMap<String, LeafRepr>,
}

/// The maximum reference-chain depth a fold walks. The bounded-everything cap:
/// a chain deeper than this is treated exactly as a cycle is — unfolded, never
/// guessed. Well beyond any real derivation (`WINDOW` above is depth 2).
const MAX_CHAIN_DEPTH: u32 = 64;

/// Fold every `const` declared by `files` and register each settled value in
/// `interner`.
///
/// `files` yields `(module, tree, src)` in **closure order** — the order the
/// linker received them. A module whose header and impl both spell one `const`
/// therefore writes twice and the LAST spelling wins, which is the acceptance
/// `tests/capability/header_and_impl_const_may_disagree_silently.cktest` pins
/// (until the header contract is enforced, both spellings are legal and only
/// one is live). The driver's codegen-immediate fold reads this same table, so
/// the two can never tell different stories about one const.
pub(crate) fn fold_module_consts<'a>(
    files: impl IntoIterator<Item = (ModuleId, &'a SyntaxNode, &'a str)>,
    modules: &ProjectModuleTable,
    interner: &mut Interner,
) {
    // Phase 1 — collect each const's initializer, keyed by the handle its
    // module scope binds the name to. Later spellings overwrite earlier ones.
    let files: Vec<(ModuleId, &'a SyntaxNode, &'a str)> = files.into_iter().collect();
    let mut inits: HashMap<ConstId, Init<'a>> = HashMap::new();
    for &(module, tree, src) in &files {
        let Some(scope) = modules.scope(module) else {
            continue;
        };
        for node in child_nodes(tree) {
            let Some(DeclHead::Const(decl)) = DeclHead::from_node(node) else {
                continue;
            };
            let (Some(name), Some(value)) = (decl.name(), decl.value()) else {
                continue;
            };
            let sym = interner.intern(name.text(src));
            let Some(ItemRef::Const(id)) = scope.lookup(sym).map(|e| e.item) else {
                continue;
            };
            let owner = interner.resolve(interner.module_data(module).name);
            let qualified = interner.intern(&format!("{owner}::{}", name.text(src)));
            interner.register_qualified_const(qualified, id);
            let repr = decl
                .ty()
                .and_then(|ty| declared_scalar(ty.node(), src, interner))
                .unwrap_or_else(LeafRepr::word_int);
            let ty_name = decl.ty().and_then(|ty| {
                let span = ty.node().span;
                let text = src.get(span.start.to_usize()..span.end.to_usize())?.trim();
                text.rsplit("::").next()
            });
            inits.insert(
                id,
                Init {
                    value,
                    src,
                    module,
                    repr,
                    ty_name,
                    field_reprs: HashMap::new(),
                },
            );
        }
    }
    // Phase 1b — a record const's fields fold at their declared scalars.
    for init in inits.values_mut() {
        let Some(record) = init.ty_name else {
            continue;
        };
        for (field, ty, src) in record_field_decls(files.iter().map(|&(_, t, s)| (t, s)), record) {
            if let Some(repr) = declared_scalar(ty, src, interner) {
                init.field_reprs.insert(field.to_owned(), repr);
            }
        }
    }
    // Phase 2 — evaluate every collected initializer, memoized. A cycle is
    // caught by the per-root visiting set and the whole cycle stays unfolded.
    // The sweep runs over a key snapshot in ascending `ConstId` (a dense
    // allocation index minted in source order) so the table is built in an
    // order that is reproducible process to process, never `RandomState`'s.
    let mut roots: Vec<ConstId> = inits.keys().copied().collect();
    roots.sort_unstable();
    let mut memo: HashMap<ConstId, Option<ConstScalar>> = HashMap::new();
    for id in roots {
        let mut visiting = HashSet::new();
        if let Some(value) = eval_const(id, &inits, modules, interner, &mut memo, &mut visiting) {
            interner.register_const_value(id, value);
        }
        // A const RECORD folds field by field, each at its declared scalar:
        // each field whose initializer is in the frame is a known value
        // (`measured.myfile`).
        let fields: Vec<String> = record_fields(inits[&id].value, inits[&id].src)
            .map(|(name, _)| name.to_owned())
            .collect();
        for field in fields {
            let mut visiting = HashSet::new();
            let ctx = (&inits, modules);
            if let Some(value) = eval_field(id, &field, ctx, interner, &mut memo, &mut visiting, 0)
            {
                let sym = interner.intern(&field);
                interner.register_const_field(id, sym, value);
            }
        }
    }
}

/// The declared fields of the record named `record` (its last path segment)
/// among `files`, each as its name, its type node and the source that node
/// spans, in declaration order; empty when no file declares it. The one lookup
/// the link-time fold ([`fold_module_consts`]) and the driver's const-record
/// admission both read, so a field's type is found by one law.
pub fn record_field_decls<'a>(
    files: impl IntoIterator<Item = (&'a SyntaxNode, &'a str)>,
    record: &str,
) -> Vec<(&'a str, &'a SyntaxNode, &'a str)> {
    files
        .into_iter()
        .flat_map(|(tree, src)| child_nodes(tree).map(move |n| (n, src)))
        .find_map(|(n, src)| match DeclHead::from_node(n) {
            Some(DeclHead::Record(r)) if r.name()?.text(src) == record => Some(
                r.fields()
                    .filter_map(|field| Some((field.name()?.text(src), field.ty()?.node(), src)))
                    .collect(),
            ),
            _ => None,
        })
        .unwrap_or_default()
}

/// The `(field name, initializer)` pairs of a record-literal node
/// `R { f: v, … }`; empty for any other node.
fn record_fields<'n>(
    node: &'n SyntaxNode,
    src: &'n str,
) -> impl Iterator<Item = (&'n str, &'n SyntaxNode)> {
    let list = (node.kind == SyntaxKind::RecordExpr)
        .then(|| child_nodes(node).find(|n| n.kind == SyntaxKind::RecordExprFieldList))
        .flatten();
    list.into_iter()
        .flat_map(child_nodes)
        .filter(|n| n.kind == SyntaxKind::RecordExprField)
        .filter_map(move |f| {
            let name = f.children.iter().find_map(|c| match c {
                SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident => {
                    src.get(t.span.start.to_usize()..t.span.end.to_usize())
                }
                _ => None,
            })?;
            Some((name, child_nodes(f).next()?))
        })
}

/// The folded value of the field `field` of the record const `target`: the
/// field's own initializer, evaluated in the const's module at the field's
/// declared scalar (the default word when it declares none). `None` when the
/// const is not a record literal, has no such field, or the field does not
/// fold. A field reading its own const is a cycle, and does not fold.
fn eval_field(
    target: ConstId,
    field: &str,
    (inits, modules): (&HashMap<ConstId, Init<'_>>, &ProjectModuleTable),
    interner: &mut Interner,
    memo: &mut HashMap<ConstId, Option<ConstScalar>>,
    visiting: &mut HashSet<ConstId>,
    depth: u32,
) -> Option<ConstScalar> {
    let init = inits.get(&target)?;
    let (_, value) = record_fields(init.value, init.src).find(|(name, _)| *name == field)?;
    if !visiting.insert(target) {
        return None;
    }
    let repr = init
        .field_reprs
        .get(field)
        .copied()
        .unwrap_or_else(LeafRepr::word_int);
    let result = eval_expr(
        value,
        init.src,
        (init.module, repr),
        inits,
        modules,
        interner,
        memo,
        visiting,
        depth + 1,
    );
    visiting.remove(&target);
    result
}

/// The folded value of const `id`, memoized. `None` — no initializer collected,
/// an unfoldable form, a cycle, or overflowing arithmetic.
fn eval_const(
    id: ConstId,
    inits: &HashMap<ConstId, Init<'_>>,
    modules: &ProjectModuleTable,
    interner: &mut Interner,
    memo: &mut HashMap<ConstId, Option<ConstScalar>>,
    visiting: &mut HashSet<ConstId>,
) -> Option<ConstScalar> {
    if let Some(v) = memo.get(&id) {
        return v.clone();
    }
    if !visiting.insert(id) {
        return None; // a reference cycle — nothing to fold
    }
    let result = inits.get(&id).and_then(|init| {
        eval_expr(
            init.value,
            init.src,
            (init.module, init.repr),
            inits,
            modules,
            interner,
            memo,
            visiting,
            0,
        )
    });
    visiting.remove(&id);
    memo.insert(id, result.clone());
    result
}

/// Evaluate one initializer expression node, its arithmetic at `repr`. Every
/// arm is exact or `None`.
#[allow(clippy::too_many_arguments)]
// Reason: the fold threads its collected initializers, the module table, the
// interner, and the memo + cycle sets through one recursive walk; bundling them
// would only move the unpacking inward.
fn eval_expr(
    node: &SyntaxNode,
    src: &str,
    (module, repr): (ModuleId, LeafRepr),
    inits: &HashMap<ConstId, Init<'_>>,
    modules: &ProjectModuleTable,
    interner: &mut Interner,
    memo: &mut HashMap<ConstId, Option<ConstScalar>>,
    visiting: &mut HashSet<ConstId>,
    depth: u32,
) -> Option<ConstScalar> {
    if depth > MAX_CHAIN_DEPTH {
        return None;
    }
    match node.kind {
        SyntaxKind::Literal => read_literal(node, src),
        SyntaxKind::ParenExpr => {
            let inner = child_nodes(node).next()?;
            eval_expr(
                inner,
                src,
                (module, repr),
                inits,
                modules,
                interner,
                memo,
                visiting,
                depth,
            )
        }
        SyntaxKind::PathExpr => {
            let target = const_of_path(node, src, module, modules, interner)?;
            eval_const(target, inits, modules, interner, memo, visiting)
        }
        // `measured.myfile`, `Project::measured.myfile`: a const record's field.
        SyntaxKind::MemberExpr => {
            let receiver = child_nodes(node).next()?;
            if receiver.kind != SyntaxKind::PathExpr {
                return None;
            }
            let field = ck_syntax::MemberExpr::from_node(node)?.field_name()?;
            let target = const_of_path(receiver, src, module, modules, interner)?;
            let ctx = (inits, modules);
            eval_field(
                target,
                field.text(src),
                ctx,
                interner,
                memo,
                visiting,
                depth,
            )
        }
        SyntaxKind::UnaryExpr => {
            let operand = child_nodes(node).next()?;
            let op = prefix_method(node)?;
            let value = int_word(&eval_expr(
                operand,
                src,
                (module, repr),
                inits,
                modules,
                interner,
                memo,
                visiting,
                depth + 1,
            )?)?;
            fold_step(op, repr, value, 0).map(ConstScalar::Int)
        }
        SyntaxKind::BinaryExpr => {
            let mut operands = child_nodes(node);
            let (lhs, rhs) = (operands.next()?, operands.next()?);
            let op = arith_method(node)?;
            let lhs = int_word(&eval_expr(
                lhs,
                src,
                (module, repr),
                inits,
                modules,
                interner,
                memo,
                visiting,
                depth + 1,
            )?)?;
            let rhs = int_word(&eval_expr(
                rhs,
                src,
                (module, repr),
                inits,
                modules,
                interner,
                memo,
                visiting,
                depth + 1,
            )?)?;
            fold_step(op, repr, lhs, rhs).map(ConstScalar::Int)
        }
        _ => None,
    }
}

/// The `i64` word of a folded `Int`, or `None` for a `Bool` or a `String` —
/// arithmetic over either is outside the frame.
fn int_word(v: &ConstScalar) -> Option<i64> {
    match v {
        ConstScalar::Int(bits) => Some(*bits),
        ConstScalar::Bool(_) | ConstScalar::Str(_) => None,
    }
}

/// The value of a `Literal` node — an integer, a boolean or a string, read from
/// the node's own span exactly as the lowering pass's one literal reader does.
/// Every other literal kind (char, float, pattern) is outside the frame.
///
/// A pinned literal's span covers its value turbofish (`42::<u8>`), so the
/// NUMBER is everything before the `::`. A string is read whole instead: the
/// same trailing target may follow it (`"hi"::String<8>`), but a `::` may also
/// be inside the text, and only [`ck_hir::decode_str_literal`] — which stops at
/// the literal's own closing `"` — can tell the two apart. That decoder is also
/// what makes the bytes here the bytes codegen emits: the ONE escape table.
fn read_literal(node: &SyntaxNode, src: &str) -> Option<ConstScalar> {
    let kind = node.children.iter().find_map(|child| match child {
        SyntaxChild::Token(t)
            if matches!(
                t.kind,
                SyntaxKind::IntLit
                    | SyntaxKind::TrueKw
                    | SyntaxKind::FalseKw
                    | SyntaxKind::StringLit
            ) =>
        {
            Some(t.kind)
        }
        _ => None,
    })?;
    let text = src
        .get(node.span.start.to_usize()..node.span.end.to_usize())?
        .trim();
    match kind {
        SyntaxKind::IntLit => read_int_text(text.split("::").next()?.trim()).map(ConstScalar::Int),
        SyntaxKind::StringLit => {
            ck_hir::decode_str_literal(text).map(|s| ConstScalar::Str(s.into_boxed_str()))
        }
        SyntaxKind::TrueKw => Some(ConstScalar::Bool(true)),
        SyntaxKind::FalseKw => Some(ConstScalar::Bool(false)),
        // Unreachable: `kind` came from the guard above, which admits exactly
        // the four kinds already handled. Spelled as `None` rather than as a
        // `_ => Bool(false)` catch-all so that widening that guard — a
        // `FloatLit`, say — cannot silently fold the new literal to `false`.
        _ => None,
    }
}

/// The `i64` an integer literal's source text names, `_` digit separators
/// ignored. The one integer reader of this frame, so a literal spelled
/// `1_000` settles to the same number wherever the fold meets it — a `const`
/// initializer, a type-level value expression, or the checker's HIR entry
/// (`ck_types::known_value`), which reads a body literal by this same law.
#[must_use]
pub fn read_int_text(text: &str) -> Option<i64> {
    let cleaned: String = text.chars().filter(|c| *c != '_').collect();
    cleaned.parse().ok()
}

/// The [`ConstId`] a value-position path names, or `None` when it names
/// anything else. A single-segment path (`W`) resolves through the referencing
/// module's own scope; a two-segment path (`Widths::W`) anchors on the named
/// module first — the same two shapes name resolution admits.
fn const_of_path(
    node: &SyntaxNode,
    src: &str,
    module: ModuleId,
    modules: &ProjectModuleTable,
    interner: &mut Interner,
) -> Option<ConstId> {
    let segments: Vec<&str> = node
        .children
        .iter()
        .filter_map(|child| match child {
            SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident => {
                src.get(t.span.start.to_usize()..t.span.end.to_usize())
            }
            _ => None,
        })
        .collect();
    let (owner, name) = match segments.as_slice() {
        [name] => (module, *name),
        [module_name, name] => {
            let sym = interner.intern(module_name);
            (modules.module(sym)?, *name)
        }
        _ => return None,
    };
    let sym = interner.intern(name);
    match modules.scope(owner)?.lookup(sym).map(|e| e.item) {
        Some(ItemRef::Const(id)) => Some(id),
        _ => None,
    }
}

/// The trait-method name a `BinaryExpr`'s operator glyph desugars to, read off
/// the settled operator table through the SAME operator-token reader body
/// lowering uses — never a glyph matched in Rust (`plan_operators.md` §3/§4).
/// `None` for an undeclared glyph or one whose desugar is not a trait method
/// (`&&` / `||`, the witness-less short-circuit forms).
fn arith_method(node: &SyntaxNode) -> Option<&'static str> {
    let (glyph, _) = crate::lower::op_token(node)?;
    match ck_parser::standard_operator_table().infix_desugar(glyph) {
        Some(Desugar::TraitMethod(method)) => Some(method),
        _ => None,
    }
}

/// The trait-method name a `UnaryExpr`'s prefix glyph desugars to, read off
/// the settled operator table exactly as [`arith_method`] reads an infix one.
/// `None` for the type-algebra WORD `not` (grammar, not an operator) and for
/// an undeclared glyph.
fn prefix_method(node: &SyntaxNode) -> Option<&'static str> {
    let (glyph, _) = crate::lower::op_token(node)?;
    match ck_parser::standard_operator_table().prefix_desugar(glyph) {
        Some(Desugar::TraitMethod(method)) => Some(method),
        _ => None,
    }
}

/// One step of the frame's integer arithmetic: `method` (an operator's trait
/// method, `add` for `+`, `neg` for a prefix `-`, which reads `lhs` alone) over
/// known values at `repr`, through the one exact integer fold
/// ([`ck_hir::fold_int`]). `None` when the method is outside the integer set,
/// when the step has no answer at `repr` (`i64::MAX + 1`, `0 - 1` at `u8`, a
/// division by zero), and when the answer is a `u64` past `2^63`, which the
/// frame's `i64` word cannot carry.
fn fold_step(method: &str, repr: LeafRepr, lhs: i64, rhs: i64) -> Option<i64> {
    let (op, arity) = IntOp::of_method(method)?;
    let held = |v: i64| repr.hold(i128::from(v)).ok();
    let word = match arity {
        Arity::Binary => ck_hir::fold_int(op, repr, held(lhs)?, held(rhs)?),
        Arity::Negation => ck_hir::fold_neg(repr, held(lhs)?),
    }
    .ok()?;
    i64::try_from(repr.read(word)).ok()
}

/// The scalar a `const`'s ascription names (`u8`, `Int`, `Size`), resolved
/// through the well-known-scalar registry every leaf and alias spelling lands
/// in. `None` for any other ascription (a record, `Bool`, `String`).
fn declared_scalar(ty: &SyntaxNode, src: &str, interner: &mut Interner) -> Option<LeafRepr> {
    let text = src
        .get(ty.span.start.to_usize()..ty.span.end.to_usize())?
        .trim();
    let sym = interner.intern(text);
    let id = interner.well_known_scalar(sym)?;
    interner.leaf_repr(id).filter(|repr| !repr.float)
}

/// The number a **type-level value expression** in a generic value slot names —
/// `List<byte, 64 * 2>`, `Slot<PAGE + 1>`, `Ring<(PAGE - 1) + LEXEME>` — or
/// `None` when this frame cannot settle it.
///
/// A [`SyntaxKind::GenericValueExpr`] tree is the parser's shape for the SAME
/// closed arithmetic a `const` initializer may spell, so it folds through the
/// SAME frame: [`arith_method`] reaches an operator's method name off the
/// settled operator table (never a glyph matched in Rust), [`fold_step`] does
/// the exact integer arithmetic at the slot's own scalar `repr` (`Size`), and
/// [`read_int_text`] reads a literal. Only
/// the LEAVES differ, and only in where a name's number comes from: an
/// initializer walks to the referenced const's own initializer, while a type
/// slot reads the already-settled [`Interner::const_int`] registry this same
/// fold filled during linking. There is one evaluator here, entered from two
/// CST shapes — never two that must agree.
///
/// Deliberately scoped to a **single-segment** name (`PAGE`), resolved through
/// the referencing module's own [`ModuleScope`]: the qualified `Mod::SIZE`
/// type-position axis is a later slice everywhere in the type lift
/// (`ck_types::lift::value_slot_const`), and admitting it here alone would make
/// arithmetic reach across modules where a bare reference could not.
///
/// The caller REFUSES on `None` — a size the compiler cannot compute is a
/// diagnostic (E0742), never a silent unbounded absorption (Law 1).
pub fn fold_generic_value_expr(
    node: &SyntaxNode,
    src: &str,
    (scope, repr): (&ModuleScope, LeafRepr),
    interner: &mut Interner,
) -> Option<i64> {
    fold_value_expr(node, src, (scope, repr), interner, 0)
}

/// One node of a [`SyntaxKind::GenericValueExpr`] tree, by shape: two child
/// nodes is a binary application (`a + b`), one is a parenthesised
/// sub-expression (`(a)`), none is an atom leaf. `depth` bounds the walk with
/// the same [`MAX_CHAIN_DEPTH`] the initializer fold carries.
fn fold_value_expr(
    node: &SyntaxNode,
    src: &str,
    (scope, repr): (&ModuleScope, LeafRepr),
    interner: &mut Interner,
    depth: u32,
) -> Option<i64> {
    if depth > MAX_CHAIN_DEPTH || node.kind != SyntaxKind::GenericValueExpr {
        return None;
    }
    let mut operands = child_nodes(node);
    match (operands.next(), operands.next(), operands.next()) {
        (Some(lhs), Some(rhs), None) => {
            let op = arith_method(node)?;
            let lhs = fold_value_expr(lhs, src, (scope, repr), interner, depth + 1)?;
            let rhs = fold_value_expr(rhs, src, (scope, repr), interner, depth + 1)?;
            fold_step(op, repr, lhs, rhs)
        }
        (Some(inner), None, None) => {
            fold_value_expr(inner, src, (scope, repr), interner, depth + 1)
        }
        // A projection is a const record's field when its head names a const
        // (`measured.myfile`, `Project::measured.myfile`); `a.size` over a
        // parameter names a bound no `const` frame holds, and reads `None`.
        (None, None, None) if ck_syntax::is_projection_atom(node) => {
            fold_field_atom(node, src, scope, interner)
        }
        (None, None, None) => fold_value_atom(node, src, scope, interner),
        _ => None,
    }
}

/// The value of a projection atom whose head names a record `const`: `Ident`
/// resolves through the referencing module's scope, `Module::Ident` through the
/// qualified-const registry this fold wrote. `None` for anything else, which
/// includes a parameter's `a.size`.
fn fold_field_atom(
    node: &SyntaxNode,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Option<i64> {
    let words: Vec<(SyntaxKind, &str)> = node
        .children
        .iter()
        .filter_map(|c| match c {
            SyntaxChild::Token(t) if matches!(t.kind, SyntaxKind::Ident | SyntaxKind::Dot) => src
                .get(t.span.start.to_usize()..t.span.end.to_usize())
                .map(|text| (t.kind, text)),
            _ => None,
        })
        .collect();
    let id = match words.as_slice() {
        [(_, name), (SyntaxKind::Dot, _), _] => match scope.lookup(interner.intern(name))?.item {
            ItemRef::Const(id) => id,
            _ => return None,
        },
        [(_, owner), (_, name), (SyntaxKind::Dot, _), _] => {
            let qualified = interner.intern(&format!("{owner}::{name}"));
            interner.qualified_const(qualified)?
        }
        _ => return None,
    };
    let (_, field) = words.last()?;
    let field = interner.intern(field);
    interner.const_field_int(id, field)
}

/// The value of an atom leaf: an `IntLit` token, or an `Ident` naming a module
/// `const` this fold already settled. A name that binds no const, or one whose
/// initializer did not fold, is `None` — the compiler has no number for it.
fn fold_value_atom(
    node: &SyntaxNode,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Option<i64> {
    let (kind, text) = node.children.iter().find_map(|child| match child {
        SyntaxChild::Token(t) if matches!(t.kind, SyntaxKind::Ident | SyntaxKind::IntLit) => src
            .get(t.span.start.to_usize()..t.span.end.to_usize())
            .map(|text| (t.kind, text)),
        _ => None,
    })?;
    if kind == SyntaxKind::IntLit {
        return read_int_text(text);
    }
    let sym = interner.intern(text);
    let ItemRef::Const(id) = scope.lookup(sym)?.item else {
        return None;
    };
    interner.const_int(id)
}

#[cfg(test)]
#[path = "const_values/tests.rs"]
mod tests;
