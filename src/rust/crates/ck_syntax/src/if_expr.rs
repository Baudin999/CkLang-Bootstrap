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

/// Accessor tests over hand-built CSTs — the shape `ck_parser::parse_if_expr`
/// produces, written out node by node (the `ast/tests.rs` convention; this
/// crate cannot depend on the parser).
///
/// **They fail when the accessors are weakened**, which is the only reason to
/// trust them. Two mutations, run 2026-08-10:
///
/// - `condition()` → `first_node(self.0)` (the naive reader):
///   `a_recovered_if_with_no_condition_does_not_read_its_body_as_one` fails —
///   the then-`Block` comes back as the condition.
/// - `else_branch()` → the `ElseBranch` node itself rather than its body:
///   three fail — `each_slot_reads_its_own_node`,
///   `an_else_if_link_reads_back_as_a_nested_if_not_a_block`, and
///   `a_recovered_else_with_no_body_reads_none`.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SyntaxBuilder, SyntaxChild};
    use ck_lex::Token;
    use ck_span::{BytePos, FileId, Span};

    fn tok(kind: SyntaxKind, start: u32, end: u32) -> Token {
        Token {
            kind,
            span: Span::new(FileId(0), BytePos(start), BytePos(end)),
        }
    }

    /// A `{ … }` block child at `[start, end)` — the parser builds one for the
    /// then-branch and one for a final `else`, and their sameness of kind is
    /// exactly what the accessors have to tell apart by POSITION.
    fn block(b: &mut SyntaxBuilder, start: u32, end: u32) {
        b.start_node(SyntaxKind::Block);
        b.token(tok(SyntaxKind::LBrace, start, start + 1));
        b.token(tok(SyntaxKind::RBrace, end - 1, end));
        b.finish_node();
    }

    /// The condition slot as the parser fills it: a `PathExpr` over one `Ident`
    /// (`if c { … }` — `parse_expr(0)` under the `no_record_literal`
    /// restriction).
    fn condition(b: &mut SyntaxBuilder, start: u32, end: u32) {
        b.start_node(SyntaxKind::PathExpr);
        b.token(tok(SyntaxKind::Ident, start, end));
        b.finish_node();
    }

    fn first_child(root: &SyntaxNode) -> &SyntaxNode {
        let SyntaxChild::Node(n) = &root.children[0] else {
            panic!("expected a node child");
        };
        n
    }

    /// `if c { } else { }` — the complete shape, spans laid out so every slot
    /// is identifiable by its span alone.
    fn if_else() -> SyntaxNode {
        let mut b = SyntaxBuilder::new(FileId(0));
        b.start_node(SyntaxKind::SourceFile);
        b.start_node(SyntaxKind::IfExpr);
        b.token(tok(SyntaxKind::If, 0, 2));
        condition(&mut b, 3, 4);
        block(&mut b, 5, 8);
        b.start_node(SyntaxKind::ElseBranch);
        b.token(tok(SyntaxKind::Else, 9, 13));
        block(&mut b, 14, 17);
        b.finish_node();
        b.finish_node();
        b.finish_root()
    }

    /// A node's span as a plain `[start, end)` pair — the whole identity of a
    /// slot in these fixtures, since every slot is laid out at a distinct range.
    fn span(node: &SyntaxNode) -> (usize, usize) {
        (node.span.start.to_usize(), node.span.end.to_usize())
    }

    #[test]
    fn from_node_accepts_only_an_if_expr() {
        let root = if_else();
        let ife = first_child(&root);
        assert!(IfExpr::from_node(ife).is_some());
        // The then-branch `Block` is a node, but it is not an `if`.
        let SyntaxChild::Node(then) = &ife.children[2] else {
            panic!("expected the then-branch node");
        };
        assert_eq!(then.kind, SyntaxKind::Block);
        assert!(
            IfExpr::from_node(then).is_none(),
            "a `Block` must not project as an `IfExpr`",
        );
    }

    #[test]
    fn each_slot_reads_its_own_node() {
        let root = if_else();
        let ife = IfExpr::from_node(first_child(&root)).expect("IfExpr");
        // The condition is the PathExpr [3..4) — NOT either brace-delimited
        // block, both of which are `Block`s that come after it.
        assert_eq!(span(ife.condition().expect("a condition")), (3, 4));
        // The then-branch is the FIRST `Block` [5..8): the else's own block
        // [14..17) is nested one level deeper, inside the `ElseBranch`.
        assert_eq!(span(ife.then_branch().expect("a then-branch")), (5, 8));
        let els = ife.else_branch().expect("an else-branch");
        assert_eq!(span(els), (14, 17));
        assert_eq!(els.kind, SyntaxKind::Block);
    }

    #[test]
    fn an_else_less_if_has_no_else_branch() {
        let mut b = SyntaxBuilder::new(FileId(0));
        b.start_node(SyntaxKind::SourceFile);
        b.start_node(SyntaxKind::IfExpr);
        b.token(tok(SyntaxKind::If, 0, 2));
        condition(&mut b, 3, 4);
        block(&mut b, 5, 8);
        b.finish_node();
        let root = b.finish_root();
        let ife = IfExpr::from_node(first_child(&root)).expect("IfExpr");
        assert_eq!(span(ife.condition().expect("a condition")), (3, 4));
        assert_eq!(span(ife.then_branch().expect("a then-branch")), (5, 8));
        assert!(
            ife.else_branch().is_none(),
            "a bare `if` has no `ElseBranch` to read",
        );
    }

    #[test]
    fn an_else_if_link_reads_back_as_a_nested_if_not_a_block() {
        // `if c { } else if d { }` — the parser nests an `IfExpr` inside the
        // `ElseBranch` rather than minting an `ElseIfBranch` kind, which is
        // what lets the resolver's desugar recurse through the chain for free.
        let mut b = SyntaxBuilder::new(FileId(0));
        b.start_node(SyntaxKind::SourceFile);
        b.start_node(SyntaxKind::IfExpr);
        b.token(tok(SyntaxKind::If, 0, 2));
        condition(&mut b, 3, 4);
        block(&mut b, 5, 8);
        b.start_node(SyntaxKind::ElseBranch);
        b.token(tok(SyntaxKind::Else, 9, 13));
        b.start_node(SyntaxKind::IfExpr);
        b.token(tok(SyntaxKind::If, 14, 16));
        condition(&mut b, 17, 18);
        block(&mut b, 19, 22);
        b.finish_node();
        b.finish_node();
        b.finish_node();
        let root = b.finish_root();

        let outer = IfExpr::from_node(first_child(&root)).expect("IfExpr");
        let link = outer.else_branch().expect("an else-branch");
        assert_eq!(
            link.kind,
            SyntaxKind::IfExpr,
            "an `else if` link is a nested `IfExpr`, never a `Block`",
        );
        // It projects and reads as an `if` in its own right — the chain is
        // arbitrary-depth because each link is the same shape.
        let inner = IfExpr::from_node(link).expect("the link projects as an IfExpr");
        assert_eq!(span(inner.condition().expect("a condition")), (17, 18));
        assert_eq!(span(inner.then_branch().expect("a then-branch")), (19, 22));
        assert!(inner.else_branch().is_none());
    }

    #[test]
    fn a_recovered_if_with_no_condition_does_not_read_its_body_as_one() {
        // The E0048 shape: `parse_expr` produced nothing, so the `IfExpr`'s
        // first node child IS the then-branch `Block`. A `first_node` reader
        // would hand that block back as the condition and the resolver would
        // lower the body as the scrutinee.
        let mut b = SyntaxBuilder::new(FileId(0));
        b.start_node(SyntaxKind::SourceFile);
        b.start_node(SyntaxKind::IfExpr);
        b.token(tok(SyntaxKind::If, 0, 2));
        block(&mut b, 3, 6);
        b.finish_node();
        let root = b.finish_root();
        let ife = IfExpr::from_node(first_child(&root)).expect("IfExpr");
        assert!(
            ife.condition().is_none(),
            "a recovered `if` has no condition — its body is not one",
        );
        assert_eq!(span(ife.then_branch().expect("a then-branch")), (3, 6));
    }

    #[test]
    fn a_recovered_else_with_no_body_reads_none() {
        // The E0081 shape: `else` followed by neither `{` nor `if`, so the
        // `ElseBranch` closes empty. The child EXISTS — only reading into it
        // tells the difference.
        let mut b = SyntaxBuilder::new(FileId(0));
        b.start_node(SyntaxKind::SourceFile);
        b.start_node(SyntaxKind::IfExpr);
        b.token(tok(SyntaxKind::If, 0, 2));
        condition(&mut b, 3, 4);
        block(&mut b, 5, 8);
        b.start_node(SyntaxKind::ElseBranch);
        b.token(tok(SyntaxKind::Else, 9, 13));
        b.finish_node();
        b.finish_node();
        let root = b.finish_root();
        let ife = IfExpr::from_node(first_child(&root)).expect("IfExpr");
        assert!(
            ife.else_branch().is_none(),
            "an `ElseBranch` the parser could not complete carries no body",
        );
        // The slots before it still read — recovery is per-slot, not whole-node.
        assert_eq!(span(ife.condition().expect("a condition")), (3, 4));
        assert_eq!(span(ife.then_branch().expect("a then-branch")), (5, 8));
    }
}
