//! Operator lowering — binary (`lhs op rhs`), prefix unary (`op operand`), and
//! the value-position type test (`value is Type`). Split out of `lower/mod.rs`
//! so it stays under the R3 per-file line cap, mirroring `match_lower.rs`. The
//! methods are `impl Lowering` blocks over the same struct.
//!
//! **Operators B2 — the compiler knows no operator (`plan_operators.md` §3/§4).**
//! Every SYMBOL operator (`+`, `==`, `<<`, `&&`, `!`, …) is declared in
//! `Operators.ck`; the parser already fed it into the CST. Here we read the
//! declared [`Desugar`](ck_parser::Desugar) off the settled operator table
//! ([`ck_parser::standard_operator_table`]) and rewrite the application from its
//! declaration BODY — never a hard-coded operator/method name:
//!
//! - a `= trait.METHOD(a, b)` operator → a **data-last** [`ExprKind::MethodCall`]
//!   (`a + b` → `add(a, b)` with `b` the receiver, `[a]` the leading args — the
//!   exact operand order the coherence probe projects its key from). Arithmetic,
//!   comparison, bitwise, shift, concat, and the prefix `-`/`~`/`!` all take this
//!   one path; the trait impls (`Prelude.ck`) bottom out in `Floor.*`.
//! - a witness-less `&&` / `||` (`= if a { … } else { … }`) → an
//!   [`ExprKind::ShortCircuit`] carrying the declared `then_is_rhs`.
//!
//! The type-algebra WORDS `and` / `or` / `not` are **grammar, not operators**
//! (owner ruling): they never touch the operator table — they lower to the
//! compile-time-only [`ExprKind::TypeLogic`] / [`ExprKind::TypeNeg`] nodes.

use ck_hir::{ExprId, ExprKind, LogicOp};
use ck_parser::Desugar;
use ck_span::Span;
use ck_syntax::{SyntaxChild, SyntaxKind, SyntaxNode, TypeTestExpr, child_nodes};

use super::Lowering;

impl Lowering<'_> {
    /// Lower a `BinaryExpr` (`lhs op rhs`). The parser's Pratt loop emits the
    /// shape `[lhs_node, op_token, rhs_node]`; we read the two operand nodes and
    /// the operator token, then desugar by CONTENT:
    ///
    /// - the type-algebra words `and` / `or` (keyword tokens) → the compile-time
    ///   [`ExprKind::TypeLogic`] narrowing node (grammar, not an operator);
    /// - every declared SYMBOL operator → its [`Desugar`] read off the operator
    ///   table: a `trait.METHOD` body becomes a data-last [`ExprKind::MethodCall`]
    ///   (receiver = RHS, args = `[LHS]`), a witness-less `if` body becomes an
    ///   [`ExprKind::ShortCircuit`].
    ///
    /// An undeclared glyph (the parser already errored) or a malformed node
    /// falls through to a spanned `Unsupported`, keeping the tree total.
    pub(super) fn lower_binary(&mut self, node: &SyntaxNode, span: Span) -> ExprId {
        let mut nodes = child_nodes(node);
        let (Some(l), Some(r)) = (nodes.next(), nodes.next()) else {
            return self.builder.alloc(ExprKind::Unsupported, span);
        };
        let Some((op_kind, op_span)) = op_token(node) else {
            return self.builder.alloc(ExprKind::Unsupported, span);
        };
        // The type-algebra words are grammar, not table operators.
        if let Some(op) = type_logic_of(op_kind) {
            let lhs = self.lower_expr(l);
            let rhs = self.lower_expr(r);
            return self
                .builder
                .alloc(ExprKind::TypeLogic { op, lhs, rhs }, span);
        }
        match ck_parser::standard_operator_table().infix_desugar(op_kind) {
            Some(Desugar::TraitMethod(method)) => {
                // Data-last: RHS is the receiver, LHS the single leading arg.
                let receiver = self.lower_expr(r);
                let lhs = self.lower_expr(l);
                let method = self.interner.intern(method);
                self.builder.alloc(
                    ExprKind::MethodCall {
                        receiver,
                        method,
                        method_span: op_span,
                        args: vec![lhs],
                    },
                    span,
                )
            }
            Some(Desugar::ShortCircuit { then_is_rhs }) => {
                let lhs = self.lower_expr(l);
                let rhs = self.lower_expr(r);
                self.builder.alloc(
                    ExprKind::ShortCircuit {
                        then_is_rhs: *then_is_rhs,
                        lhs,
                        rhs,
                    },
                    span,
                )
            }
            None => self.builder.alloc(ExprKind::Unsupported, span),
        }
    }

    /// Lower a `UnaryExpr` (`op operand`). The prefix WORD `not` → the
    /// compile-time [`ExprKind::TypeNeg`] narrowing node (grammar); every prefix
    /// SYMBOL (`-` / `~` / `!`) → its declared [`Desugar::TraitMethod`] as a
    /// data-last [`ExprKind::MethodCall`] on the operand (`-a` → `neg(a)`,
    /// `!a` → `not(a)`).
    pub(super) fn lower_unary(&mut self, node: &SyntaxNode, span: Span) -> ExprId {
        let Some((op_kind, op_span)) = op_token(node) else {
            return self.builder.alloc(ExprKind::Unsupported, span);
        };
        let Some(operand_node) = child_nodes(node).next() else {
            return self.builder.alloc(ExprKind::Unsupported, span);
        };
        if op_kind == SyntaxKind::Not {
            let operand = self.lower_expr(operand_node);
            return self.builder.alloc(ExprKind::TypeNeg { operand }, span);
        }
        match ck_parser::standard_operator_table().prefix_desugar(op_kind) {
            Some(Desugar::TraitMethod(method)) => {
                let receiver = self.lower_expr(operand_node);
                let method = self.interner.intern(method);
                self.builder.alloc(
                    ExprKind::MethodCall {
                        receiver,
                        method,
                        method_span: op_span,
                        args: Vec::new(),
                    },
                    span,
                )
            }
            // A prefix `ShortCircuit` is not a declared form; fall through.
            Some(Desugar::ShortCircuit { .. }) | None => {
                self.builder.alloc(ExprKind::Unsupported, span)
            }
        }
    }

    /// Lower a `TypeTestExpr` (`value is Type` / `value is not Type`) to
    /// [`ExprKind::TypeTest`]. Only the tested value and the negation flag are
    /// carried; the asserted type is read off the CST by the type stage at this
    /// node's span (the manifest-read discipline a type-assert pattern uses).
    /// A missing value operand (parser-recovered) keeps a spanned `Unsupported`
    /// so the tree stays total.
    pub(super) fn lower_type_test(&mut self, node: &SyntaxNode, span: Span) -> ExprId {
        let test = TypeTestExpr::from_node(node);
        let value = match test.and_then(|t| t.value()) {
            Some(v) => self.lower_expr(v),
            None => return self.builder.alloc(ExprKind::Unsupported, span),
        };
        let negated = test.is_some_and(|t| t.is_negated());
        self.builder
            .alloc(ExprKind::TypeTest { value, negated }, span)
    }
}

/// The operator/keyword token of a `BinaryExpr` / `UnaryExpr` node — its single
/// non-trivia, non-node child. `None` for a parser-recovered node missing its
/// operator.
///
/// `pub(crate)` so the module-`const` fold ([`crate::const_values`]) reads an
/// operator off the SAME shape this lowering does — one reader, so the fold's
/// arithmetic frame can never drift from the desugar's.
pub(crate) fn op_token(node: &SyntaxNode) -> Option<(SyntaxKind, Span)> {
    node.children.iter().find_map(|c| match c {
        SyntaxChild::Token(t) if !is_trivia(t.kind) => Some((t.kind, t.span)),
        _ => None,
    })
}

/// The type-algebra connective a keyword token names (the WORDS `and` / `or`),
/// or `None` for a symbol operator (handled by the operator table). `is` /
/// `is not` is a distinct `TypeTestExpr` node and never reaches this matcher.
fn type_logic_of(kind: SyntaxKind) -> Option<LogicOp> {
    match kind {
        SyntaxKind::And => Some(LogicOp::And),
        SyntaxKind::Or => Some(LogicOp::Or),
        _ => None,
    }
}

/// Trivia tokens carry no operator meaning — skipped when finding a node's
/// operator token. Mirrors `ck_syntax`'s private predicate (not re-exported).
const fn is_trivia(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::Whitespace
            | SyntaxKind::Newline
            | SyntaxKind::LineComment
            | SyntaxKind::BlockComment
            | SyntaxKind::DocComment
            | SyntaxKind::ProseBlock
    )
}
