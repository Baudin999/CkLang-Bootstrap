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
//! - the integer operators `+ - * / %`, evaluated with CHECKED arithmetic — an
//!   overflow, a division by zero, or a reference cycle does not fold;
//! - the prefix negation `-x`, CHECKED the same way: `-(i64::MIN)` does not
//!   fold (owner ruling 2026-09-29, "`-1` is as known as `258`").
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
//! [`fold_arith`] / [`read_int_text`] core. A `GenericValueExpr` tree is just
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

use ck_hir::{ConstId, ConstScalar, Interner, ItemRef, ModuleId, ModuleScope};
use ck_parser::Desugar;
use ck_syntax::{DeclHead, SyntaxChild, SyntaxKind, SyntaxNode, child_nodes};

use crate::ProjectModuleTable;

/// One `const` declaration's foldable text: the initializer node, the source it
/// spans, and the module whose scope its references resolve against.
struct Init<'a> {
    value: &'a SyntaxNode,
    src: &'a str,
    module: ModuleId,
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
    let mut inits: HashMap<ConstId, Init<'a>> = HashMap::new();
    for (module, tree, src) in files {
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
            inits.insert(id, Init { value, src, module });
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
        // A const RECORD folds field by field: each field whose initializer is
        // in the frame is a known value (`measured.myfile`).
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
/// field's own initializer, evaluated in the const's module. `None` when the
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
    let result = eval_expr(
        value,
        init.src,
        init.module,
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
            init.module,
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

/// Evaluate one initializer expression node. Every arm is exact or `None`.
#[allow(clippy::too_many_arguments)]
// Reason: the fold threads its collected initializers, the module table, the
// interner, and the memo + cycle sets through one recursive walk; bundling them
// would only move the unpacking inward.
fn eval_expr(
    node: &SyntaxNode,
    src: &str,
    module: ModuleId,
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
                inner, src, module, inits, modules, interner, memo, visiting, depth,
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
                module,
                inits,
                modules,
                interner,
                memo,
                visiting,
                depth + 1,
            )?)?;
            fold_prefix(op, value).map(ConstScalar::Int)
        }
        SyntaxKind::BinaryExpr => {
            let mut operands = child_nodes(node);
            let (lhs, rhs) = (operands.next()?, operands.next()?);
            let op = arith_method(node)?;
            let lhs = int_word(&eval_expr(
                lhs,
                src,
                module,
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
                module,
                inits,
                modules,
                interner,
                memo,
                visiting,
                depth + 1,
            )?)?;
            fold_arith(op, lhs, rhs).map(ConstScalar::Int)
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

/// Apply one prefix method to a word, with CHECKED arithmetic: `neg` of
/// `i64::MIN` has no `i64` answer and refuses the fold rather than wrapping,
/// and every other prefix method (`~`, `!`) is outside the integer frame.
///
/// Public for the same reason as [`fold_arith`]: the checker's known-value
/// walk (`ck_types::known_value`) folds `let x: u8 = -1` through this same
/// function, so `-1` is known by one definition wherever the compiler asks.
#[must_use]
pub fn fold_prefix(method: &str, value: i64) -> Option<i64> {
    match method {
        "neg" => value.checked_neg(),
        _ => None,
    }
}

/// Apply one arithmetic method to a pair of words, with CHECKED arithmetic: an
/// overflow, a division by zero, or a method outside the closed integer set
/// (`+ - * / %`) refuses the fold rather than wrapping or trapping.
///
/// Public because the frame has a THIRD entry and still one evaluator: the
/// checker folds a body expression (`let x: u8 = 250 + 8`) through this same
/// table (`ck_types::known_value`), so a value is "known at compile time" by one
/// definition wherever the compiler asks.
#[must_use]
pub fn fold_arith(method: &str, lhs: i64, rhs: i64) -> Option<i64> {
    fold_arith_exact(method, lhs, rhs).and_then(|v| i64::try_from(v).ok())
}

/// The EXACT answer of one arithmetic method, in `i128`, where no word pair
/// overflows; `None` for a division by zero or a method outside `+ - * / %`.
/// The checker reads it (`ck_types::known_value`) to refuse an operator whose
/// known value its type does not hold, E0764: `200::u8 + 100::u8` is 300.
#[must_use]
pub fn fold_arith_exact(method: &str, lhs: i64, rhs: i64) -> Option<i128> {
    let (lhs, rhs) = (i128::from(lhs), i128::from(rhs));
    match method {
        "add" => Some(lhs + rhs),
        "sub" => Some(lhs - rhs),
        "mul" => Some(lhs * rhs),
        "div" => lhs.checked_div(rhs),
        "rem" => lhs.checked_rem(rhs),
        _ => None,
    }
}

/// The number a **type-level value expression** in a generic value slot names —
/// `List<byte, 64 * 2>`, `Slot<PAGE + 1>`, `Ring<(PAGE - 1) + LEXEME>` — or
/// `None` when this frame cannot settle it.
///
/// A [`SyntaxKind::GenericValueExpr`] tree is the parser's shape for the SAME
/// closed arithmetic a `const` initializer may spell, so it folds through the
/// SAME frame: [`arith_method`] reaches an operator's method name off the
/// settled operator table (never a glyph matched in Rust), [`fold_arith`] does
/// the CHECKED integer arithmetic, and [`read_int_text`] reads a literal. Only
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
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Option<i64> {
    fold_value_expr(node, src, scope, interner, 0)
}

/// One node of a [`SyntaxKind::GenericValueExpr`] tree, by shape: two child
/// nodes is a binary application (`a + b`), one is a parenthesised
/// sub-expression (`(a)`), none is an atom leaf. `depth` bounds the walk with
/// the same [`MAX_CHAIN_DEPTH`] the initializer fold carries.
fn fold_value_expr(
    node: &SyntaxNode,
    src: &str,
    scope: &ModuleScope,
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
            let lhs = fold_value_expr(lhs, src, scope, interner, depth + 1)?;
            let rhs = fold_value_expr(rhs, src, scope, interner, depth + 1)?;
            fold_arith(op, lhs, rhs)
        }
        (Some(inner), None, None) => fold_value_expr(inner, src, scope, interner, depth + 1),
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
mod tests {
    //! The fold's **frame gate**: exactly which initializers settle to a number
    //! and which do not. Every arm here is a law a size position depends on —
    //! a const that folds may spell a `List<byte, N>` bound or a `while<N>`
    //! count, and one that does not must stay absent so the reader refuses
    //! rather than guessing.

    use ck_hir::{ConstScalar, Interner, ItemRef};
    use ck_lex::lex;
    use ck_parser::parse;
    use ck_span::FileId;
    use ck_syntax::SyntaxNode;

    use crate::{FileRole, ModuleFile, link_project};

    /// Link one page and return `(the value of each named const, interner)`.
    /// The fold runs inside `link_project`, so this exercises the real seam.
    fn folded(src: &str, names: &[&str]) -> Vec<Option<ConstScalar>> {
        let tree: SyntaxNode = parse(FileId(0), lex(FileId(0), src)).tree;
        let mut interner = Interner::new();
        let linked = link_project(
            [ModuleFile {
                tree: &tree,
                src,
                role: FileRole::Impl,
            }],
            &mut interner,
        );
        let (module, _) = linked.modules.iter().next().expect("one module");
        names
            .iter()
            .map(|name| {
                let sym = interner.intern(name);
                let entry = linked
                    .modules
                    .scope(module)
                    .expect("scope")
                    .lookup(sym)
                    .expect("declared const");
                let ItemRef::Const(id) = entry.item else {
                    panic!("`{name}` is not a const");
                };
                interner.const_value(id)
            })
            .collect()
    }

    #[test]
    fn a_literal_initializer_folds() {
        assert_eq!(
            folded("mod M\nconst N: Int = 4096;\n", &["N"]),
            vec![Some(ConstScalar::Int(4096))]
        );
    }

    #[test]
    fn a_string_initializer_folds_to_its_decoded_bytes() {
        // `project.ck`'s `const name: String = "…"` is the most common const
        // the language has, and until 2026-08-18 it lowered only because
        // nothing read it (`tests/capability/module_const_string_is_read`).
        assert_eq!(
            folded("mod M\nconst TAG: String = \"ab\";\n", &["TAG"]),
            vec![Some(ConstScalar::Str("ab".into()))]
        );
    }

    #[test]
    fn a_string_initializer_folds_its_escapes_not_its_spelling() {
        // The bytes the registry carries are the bytes codegen emits, because
        // both sides read `ck_hir::decode_str_literal`. A six-character source
        // spelling is four bytes of rodata.
        assert_eq!(
            folded("mod M\nconst NL: String = \"a\\nb\\t\";\n", &["NL"]),
            vec![Some(ConstScalar::Str("a\nb\t".into()))]
        );
    }

    #[test]
    fn parenthesized_arithmetic_over_other_consts_folds() {
        // The whole point of the table: `WINDOW` is a derivation, and a size
        // slot may be spelled by it instead of by a hand-copied 4607.
        let out = folded(
            "mod M\nconst PAGE: Int = 4096;\nconst LEXEME: Int = 512;\n\
             const WINDOW: Int = (PAGE - 1) + LEXEME;\n",
            &["WINDOW"],
        );
        assert_eq!(out, vec![Some(ConstScalar::Int(4607))]);
    }

    #[test]
    fn a_forward_reference_folds_regardless_of_declaration_order() {
        // The fold runs after every scope exists, so `A` may name `B` even
        // though `B` is declared below it.
        let out = folded(
            "mod M\nconst A: Int = B * 2;\nconst B: Int = 21;\n",
            &["A", "B"],
        );
        assert_eq!(
            out,
            vec![Some(ConstScalar::Int(42)), Some(ConstScalar::Int(21))]
        );
    }

    #[test]
    fn each_of_the_five_integer_operators_folds() {
        let out = folded(
            "mod M\nconst A: Int = 7 + 2;\nconst B: Int = 7 - 2;\nconst C: Int = 7 * 2;\n\
             const D: Int = 7 / 2;\nconst E: Int = 7 % 2;\n",
            &["A", "B", "C", "D", "E"],
        );
        assert_eq!(
            out,
            vec![
                Some(ConstScalar::Int(9)),
                Some(ConstScalar::Int(5)),
                Some(ConstScalar::Int(14)),
                Some(ConstScalar::Int(3)),
                Some(ConstScalar::Int(1)),
            ],
            "operand order is not commutative for `-` / `/` / `%`",
        );
    }

    #[test]
    fn a_bool_literal_folds_and_is_not_an_integer() {
        // A boolean is a compile-time value but names no size: `const_int`
        // must refuse it so a `while<FLAG>` cannot become `while<1>`.
        let tree: SyntaxNode = parse(
            FileId(0),
            lex(FileId(0), "mod M\nconst FLAG: Bool = true;\n"),
        )
        .tree;
        let src = "mod M\nconst FLAG: Bool = true;\n";
        let mut interner = Interner::new();
        let linked = link_project(
            [ModuleFile {
                tree: &tree,
                src,
                role: FileRole::Impl,
            }],
            &mut interner,
        );
        let (module, _) = linked.modules.iter().next().expect("one module");
        let sym = interner.intern("FLAG");
        let ItemRef::Const(id) = linked
            .modules
            .scope(module)
            .expect("scope")
            .lookup(sym)
            .expect("declared")
            .item
        else {
            panic!("not a const");
        };
        assert_eq!(interner.const_value(id), Some(ConstScalar::Bool(true)));
        assert_eq!(interner.const_int(id), None, "a boolean names no size");
    }

    #[test]
    fn a_comparison_is_outside_the_frame() {
        // The frame's outer edge, pinned by
        // `tests/capability/bool_const_comparison_initializer_refuses_at_reference`.
        assert_eq!(
            folded("mod M\nconst A: Bool = 1 < 2;\n", &["A"]),
            vec![None]
        );
    }

    #[test]
    fn a_reference_cycle_folds_to_nothing() {
        assert_eq!(
            folded("mod M\nconst A: Int = B;\nconst B: Int = A;\n", &["A", "B"]),
            vec![None, None]
        );
    }

    #[test]
    fn overflowing_arithmetic_refuses_rather_than_wrapping() {
        let out = folded(
            "mod M\nconst BIG: Int = 9223372036854775807;\nconst OVER: Int = BIG + 1;\n",
            &["OVER"],
        );
        assert_eq!(out, vec![None], "checked arithmetic, never a wrap");
    }

    #[test]
    fn a_negation_folds_and_negating_the_minimum_refuses() {
        // `-1` is as known as `258` (owner ruling 2026-09-29), and the
        // negation is CHECKED: `-(i64::MIN)` has no `i64` answer.
        let out = folded(
            "mod M\nconst A: Int = -1;\nconst B: Int = -(2 - 5);\n\
             const MIN: Int = -9223372036854775807 - 1;\nconst C: Int = -MIN;\n",
            &["A", "B", "MIN", "C"],
        );
        assert_eq!(
            out,
            vec![
                Some(ConstScalar::Int(-1)),
                Some(ConstScalar::Int(3)),
                Some(ConstScalar::Int(i64::MIN)),
                None,
            ],
        );
    }

    #[test]
    fn division_by_zero_refuses() {
        assert_eq!(folded("mod M\nconst A: Int = 1 / 0;\n", &["A"]), vec![None]);
    }

    #[test]
    fn an_initializer_outside_the_frame_stays_out_of_the_table() {
        // A list is the other half of every `project.ck` and is NOT foldable:
        // the frame carries values whose immediate is a fixed number of words,
        // and absence here is what a reader turns into a spanned refusal.
        // (This test read `const S: String = "hi"` until 2026-08-18, when a
        // `String` const became readable — see
        // `tests/capability/module_const_string_is_read`.)
        assert_eq!(
            folded("mod M\nconst DEPS: List<String> = [];\n", &["DEPS"]),
            vec![None]
        );
    }
}
