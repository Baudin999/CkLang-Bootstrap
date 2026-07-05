//! The `with` / `with mut` expression projections — split from
//! [`crate::bodies`] to keep it under the architectural per-file line cap
//! (R3), the `ast.rs` split precedent. `with` is the copy-override /
//! projection operator (docs/records.md); `with mut` is its in-place form,
//! the language's SINGLE mutation operator
//! (docs/syntax.md#mutation-with-and-with-mut), landed for the actor
//! state-field target at MA3c-2a.

use ck_lex::SyntaxKind;

use crate::SyntaxNode;
use crate::bodies::child_nodes;

/// A `base with value` expression (`WithExpr`): the left operand (override
/// target value, or projection-target [`RecordExpr`] shell) and the right
/// operand (override / anonymous-projection brace [`RecordExpr`], or projection
/// source value). The override-vs-projection typing is the type stage's job
/// (`TY6`); the node carries only the two operand nodes.
#[derive(Debug, Clone, Copy)]
pub struct WithExpr<'a>(&'a SyntaxNode);

impl<'a> WithExpr<'a> {
    /// View `node` as a `with` expression, or `None` for a different kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::WithExpr).then_some(Self(node))
    }

    /// The left operand (the value/target before `with`) — the first child node.
    #[must_use]
    pub fn base(&self) -> Option<&'a SyntaxNode> {
        child_nodes(self.0).next()
    }

    /// The right operand (the override / projection source after `with`) — the
    /// second child node.
    #[must_use]
    pub fn value(&self) -> Option<&'a SyntaxNode> {
        child_nodes(self.0).nth(1)
    }
}

/// A `target with mut value` expression (`WithMutExpr`) — the **in-place**
/// form of the single mutation operator
/// ([syntax.md](../../../../docs/syntax.md#mutation-with-and-with-mut)):
/// mutates the `uniq` target and evaluates to `Unit`. Same two-operand shape
/// as [`WithExpr`]; the target-capability rules are downstream's job (MA3c-2a
/// lowers the actor-state-field target; `let mut` / `Buffer` are later slices).
#[derive(Debug, Clone, Copy)]
pub struct WithMutExpr<'a>(&'a SyntaxNode);

impl<'a> WithMutExpr<'a> {
    /// View `node` as a `with mut` expression, or `None` for a different kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::WithMutExpr).then_some(Self(node))
    }

    /// The mutated target (the value before `with mut`) — the first child node.
    #[must_use]
    pub fn target(&self) -> Option<&'a SyntaxNode> {
        child_nodes(self.0).next()
    }

    /// The replacement / patch operand (after `with mut`) — the second child
    /// node.
    #[must_use]
    pub fn value(&self) -> Option<&'a SyntaxNode> {
        child_nodes(self.0).nth(1)
    }
}
