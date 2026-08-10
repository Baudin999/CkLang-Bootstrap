//! Typed CST projection for the **`if` expression** (parser slice 21) — split
//! out of [`crate::bodies`] so that file stays under the R3 per-file line cap,
//! mirroring the parser's own `if_expr.rs` split and the `loops.rs` precedent.
//!
//! The node shape the parser builds (`ck_parser::Parser::parse_if_expr`) is
//! `IfExpr ::= if Expr Block ElseBranch?`, with
//! `ElseBranch ::= else (IfExpr | Block)`. An `else if` chain is therefore a
//! nested [`SyntaxKind::IfExpr`] inside the outer [`SyntaxKind::ElseBranch`],
//! which the resolver's desugar recurses through for free — there is no
//! flattened chain node to read.
//!
//! Every accessor is fail-soft: the parser recovers from a missing condition
//! (E0048), a missing then-brace (E0080) and a malformed `else` (E0081) by
//! closing the node early, so each slot reads `None` rather than panicking.

use crate::SyntaxNode;
use crate::bodies::{child_nodes, first_node, node_of_kind};
use ck_lex::SyntaxKind;

/// An `if cond { … } else { … }` expression.
#[derive(Debug, Clone, Copy)]
pub struct IfExpr<'a>(&'a SyntaxNode);

impl<'a> IfExpr<'a> {
    /// View `node` as an `if` expression, or `None` if it is a different kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::IfExpr).then_some(Self(node))
    }

    /// The condition expression. Read as the first child node that is neither
    /// the then-`Block` nor the `ElseBranch`, so a parser-recovered `if` whose
    /// condition failed to parse reads `None` instead of mistaking its body for
    /// the condition (the [`crate::WhileStmt::condition`] reader shape). The
    /// condition can never itself be a bare `Block`: the parser parses it under
    /// the `no_record_literal` restriction, so `{` opens the body.
    #[must_use]
    pub fn condition(&self) -> Option<&'a SyntaxNode> {
        child_nodes(self.0).find(|n| !matches!(n.kind, SyntaxKind::Block | SyntaxKind::ElseBranch))
    }

    /// The then-branch block — the first `Block` child (the `ElseBranch`'s own
    /// block is nested one level deeper, so it is never confused for this one).
    #[must_use]
    pub fn then_branch(&self) -> Option<&'a SyntaxNode> {
        node_of_kind(self.0, SyntaxKind::Block)
    }

    /// The else-branch body: the single node inside the `ElseBranch` child —
    /// either a `Block` (`else { … }`) or a nested `IfExpr` (`else if …`).
    /// `None` for a bare `if` and for an `else` the parser could not complete
    /// (E0081).
    #[must_use]
    pub fn else_branch(&self) -> Option<&'a SyntaxNode> {
        first_node(node_of_kind(self.0, SyntaxKind::ElseBranch)?)
    }
}
