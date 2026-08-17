//! Typed CST projection for the **loop forms** (MA1.1) — the `while<N>`
//! expression and the `a..b` / `a..=b` range — split out of [`crate::bodies`]
//! so it stays under the R3 per-file line cap (the `patterns.rs` precedent).
//! Holds the `for` statement's wrapper too (moved with the split — the
//! resolver's scope walk still classifies it via `bodies::classify_expr`).

use crate::bodies::{child_nodes, first_node, has_token, node_after_token, node_of_kind};
use crate::{SyntaxChild, SyntaxNode};
use ck_lex::SyntaxKind;

/// A `while<N> cond { body }` loop STATEMENT (MA1.1; statement-shaped like
/// `for` since MA1.1b — the closing `}` terminates it, no `;`). The bound is
/// mandatory grammar: a bare `while` was already diagnosed E0123 by the
/// parser, so a missing [`Self::bound`] here reads `None` fail-soft.
#[derive(Debug, Clone, Copy)]
pub struct WhileStmt<'a>(&'a SyntaxNode);

impl<'a> WhileStmt<'a> {
    /// View `node` as a `while` expression, or `None` if it is a different kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::WhileStmt).then_some(Self(node))
    }

    /// The declared iteration bound `N` of the `while<N>` marker, read off
    /// the [`SyntaxKind::WhileBound`] child's `IntLit` token — the exact
    /// reader shape of `FnDecl::recursion_depth` (its `rec<N>` twin).
    /// `None` when the marker is missing or malformed (the parser already
    /// diagnosed E0123/E0124).
    #[must_use]
    pub fn bound(&self, src: &str) -> Option<u64> {
        let marker = node_of_kind(self.0, SyntaxKind::WhileBound)?;
        marker.children.iter().find_map(|child| match child {
            SyntaxChild::Token(t) if t.kind == SyntaxKind::IntLit => {
                let text = &src[t.span.start.to_usize()..t.span.end.to_usize()];
                let cleaned: String = text.chars().filter(|c| *c != '_').collect();
                cleaned.parse().ok()
            }
            _ => None,
        })
    }

    /// The [`SyntaxKind::PathExpr`] naming the bound, when it was spelled as a
    /// module `const` (`while<MAX_FILES>`) rather than a literal — the other
    /// half of [`Self::bound`], and mutually exclusive with it.
    ///
    /// It is an ORDINARY path node, so name resolution binds it like any other
    /// reference (it is one) and lowering reads the resolution back off the
    /// body's span-keyed table — no second name-resolution rule for bounds.
    #[must_use]
    pub fn bound_path(&self) -> Option<&'a SyntaxNode> {
        let marker = node_of_kind(self.0, SyntaxKind::WhileBound)?;
        node_of_kind(marker, SyntaxKind::PathExpr)
    }

    /// The loop condition expression — the first child node that is neither
    /// the bound marker nor the body block. (The condition can never itself
    /// be a bare `Block`: `{` is not in the condition's Pratt tables, so the
    /// parse stops at the body brace.)
    #[must_use]
    pub fn condition(&self) -> Option<&'a SyntaxNode> {
        child_nodes(self.0).find(|n| !matches!(n.kind, SyntaxKind::WhileBound | SyntaxKind::Block))
    }

    /// The loop body block.
    #[must_use]
    pub fn body(&self) -> Option<&'a SyntaxNode> {
        node_of_kind(self.0, SyntaxKind::Block)
    }
}

/// An `a..b` / `a..=b` range expression (slice 23's infix tier). In v0 a
/// range is usable only as a `for`-loop iterable (MA1.1's minimal synthesis
/// rule — there is deliberately NO general Range type); the wrapper reads
/// the two endpoint operands and the inclusivity token.
#[derive(Debug, Clone, Copy)]
pub struct RangeExpr<'a>(&'a SyntaxNode);

impl<'a> RangeExpr<'a> {
    /// View `node` as a range expression, or `None` if it is a different kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::RangeExpr).then_some(Self(node))
    }

    /// The start endpoint (the first operand node).
    #[must_use]
    pub fn start(&self) -> Option<&'a SyntaxNode> {
        first_node(self.0)
    }

    /// The end endpoint (the second operand node). `None` on a
    /// parser-recovered range missing its right-hand side (E0048).
    #[must_use]
    pub fn end(&self) -> Option<&'a SyntaxNode> {
        child_nodes(self.0).nth(1)
    }

    /// Whether the range is inclusive (`..=`) rather than exclusive (`..`).
    #[must_use]
    pub fn inclusive(&self) -> bool {
        has_token(self.0, SyntaxKind::DotDotEq)
    }
}

/// A `for pat in iterable { body }` loop statement.
#[derive(Debug, Clone, Copy)]
pub struct ForStmt<'a>(pub(crate) &'a SyntaxNode);

impl<'a> ForStmt<'a> {
    /// View `node` as a `for` statement, or `None` if it is a different kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::ForStmt).then_some(Self(node))
    }

    /// The loop binder pattern (the first child node).
    #[must_use]
    pub fn pattern(&self) -> Option<&'a SyntaxNode> {
        first_node(self.0)
    }

    /// The iterable expression (the node after `in`, resolved before the
    /// binder is introduced).
    #[must_use]
    pub fn iterable(&self) -> Option<&'a SyntaxNode> {
        node_after_token(self.0, SyntaxKind::In)
    }

    /// The loop body block.
    #[must_use]
    pub fn body(&self) -> Option<&'a SyntaxNode> {
        node_of_kind(self.0, SyntaxKind::Block)
    }
}
