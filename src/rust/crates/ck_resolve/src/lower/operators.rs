//! Operator lowering — binary (`lhs op rhs`), prefix unary (`op operand`), and
//! the value-position type test (`value is Type`). Split out of `lower/mod.rs`
//! so it stays under the R3 per-file line cap, mirroring `match_lower.rs`. The
//! methods are `impl Lowering` blocks over the same struct.

use ck_hir::{BinOp, ExprId, ExprKind, UnOp};
use ck_span::Span;
use ck_syntax::{SyntaxChild, SyntaxKind, SyntaxNode, TypeTestExpr, child_nodes};

use super::Lowering;

impl Lowering<'_> {
    /// Lower a `BinaryExpr` (`lhs op rhs`). The parser's Pratt loop emits the
    /// shape `[lhs_node, op_token, rhs_node]` (see `ck_parser::expr`), so we
    /// read the two child nodes and find the operator token between them. The
    /// type-algebra `and` / `or` reach this matcher via [`bin_op_of_token`];
    /// an unrecognized operator falls through to `Unsupported`.
    pub(super) fn lower_binary(&mut self, node: &SyntaxNode, span: Span) -> ExprId {
        let mut nodes = child_nodes(node);
        let lhs_node = nodes.next();
        let rhs_node = nodes.next();
        let op_tok = node.children.iter().find_map(|c| match c {
            SyntaxChild::Token(t) => bin_op_of_token(t.kind),
            SyntaxChild::Node(_) => None,
        });
        match (lhs_node, rhs_node, op_tok) {
            (Some(l), Some(r), Some(op)) => {
                let lhs = self.lower_expr(l);
                let rhs = self.lower_expr(r);
                self.builder
                    .alloc(ExprKind::BinaryOp { op, lhs, rhs }, span)
            }
            _ => self.builder.alloc(ExprKind::Unsupported, span),
        }
    }

    /// Lower a `UnaryExpr` (`op operand`) — prefix `-` (numeric negation),
    /// prefix `not` (type-algebra logical negation), or prefix `!`
    /// (value-logical negation, B6a), mapped by [`un_op_of_token`].
    pub(super) fn lower_unary(&mut self, node: &SyntaxNode, span: Span) -> ExprId {
        let op_tok = node.children.iter().find_map(|c| match c {
            SyntaxChild::Token(t) => un_op_of_token(t.kind),
            SyntaxChild::Node(_) => None,
        });
        let operand_node = child_nodes(node).next();
        match (op_tok, operand_node) {
            (Some(op), Some(inner)) => {
                let operand = self.lower_expr(inner);
                self.builder.alloc(ExprKind::UnaryOp { op, operand }, span)
            }
            _ => self.builder.alloc(ExprKind::Unsupported, span),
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

/// Map an operator token kind to its HIR [`BinOp`]; `None` for a non-operator.
/// `..` / `..=` are operator tokens too, but the parser wraps them under
/// `RangeExpr` (a distinct node kind) rather than `BinaryExpr`, so they never
/// reach this matcher. The type-algebra `and` / `or` map here (locked
/// 2026-06-03); `is` / `is not` is a distinct node (`TypeTestExpr`), never a
/// `BinaryExpr`, so it never reaches this matcher.
fn bin_op_of_token(kind: SyntaxKind) -> Option<BinOp> {
    Some(match kind {
        SyntaxKind::Plus => BinOp::Add,
        SyntaxKind::Minus => BinOp::Sub,
        SyntaxKind::Star => BinOp::Mul,
        SyntaxKind::Slash => BinOp::Div,
        SyntaxKind::Percent => BinOp::Mod,
        SyntaxKind::EqEq => BinOp::Eq,
        SyntaxKind::BangEq => BinOp::Ne,
        SyntaxKind::LAngle => BinOp::Lt,
        SyntaxKind::LAngleEq => BinOp::Le,
        SyntaxKind::RAngle => BinOp::Gt,
        SyntaxKind::RAngleEq => BinOp::Ge,
        SyntaxKind::And => BinOp::And,
        SyntaxKind::Or => BinOp::Or,
        // Value-logical short-circuit connectives (B6a, SYMBOLS) — DISTINCT HIR
        // variants from the type-algebra `and` / `or`.
        SyntaxKind::AmpAmp => BinOp::AndAnd,
        SyntaxKind::PipePipe => BinOp::OrOr,
        _ => return None,
    })
}

/// Map a prefix-token kind to its HIR [`UnOp`]; `None` for a non-prefix.
/// `-` is numeric negation; `not` is the type-algebra logical negation
/// (value position, locked 2026-06-03).
fn un_op_of_token(kind: SyntaxKind) -> Option<UnOp> {
    Some(match kind {
        SyntaxKind::Minus => UnOp::Neg,
        SyntaxKind::Not => UnOp::Not,
        // Value-logical negation (B6a, SYMBOL) — a DISTINCT HIR variant from the
        // type-algebra `not`.
        SyntaxKind::Bang => UnOp::LogicalNot,
        _ => return None,
    })
}
