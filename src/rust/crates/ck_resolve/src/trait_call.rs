//! The **bare-angle qualified trait call** surface `Trait<Args>::method(a, b)`
//! (`plan_values_02.md` §1b, debt #33) — one syntactic predicate, shared by the
//! two passes that must agree on it.
//!
//! Both the value-resolution walk ([`crate::bodies`]) and the HIR lowering
//! ([`crate::lower`]) key off exactly the same callee shape, for opposite
//! reasons, so the recogniser lives here rather than being written twice:
//!
//! - **Resolution** must NOT resolve the trait head as a value reference — a
//!   trait in value position is E0301/E0303 — so it skips the callee and
//!   resolves only the argument expressions (mirroring the `SpawnExpr` target
//!   skip).
//! - **Lowering** routes the call into a data-last [`ck_hir::ExprKind::MethodCall`]
//!   so it flows through the one TY5 → coherence dispatch (never a second path);
//!   the trait's explicit type args need no HIR slot because the coherence table
//!   keys on the operand types (the args, coercion-pinned to match).

use ck_syntax::{CallExpr, PathExpr, SyntaxKind, SyntaxNode, child_nodes};

/// The callee [`PathExpr`] of a bare-angle qualified trait call
/// `Trait<Args>::method(a, b)`, or `None` when `node` is not a `CallExpr` with
/// that callee shape. Identified purely syntactically — no name resolution:
/// a callee `PathExpr` carrying a **direct** `GenericArgs` child (the trait
/// head's `<Args>`; the `::<T>` specialization nests its args inside a
/// `Turbofish`, so it is never a direct child here) **and** a trailing method
/// segment (so a lone `Trait<…>` with no method is not this form).
pub(crate) fn qualified_trait_call_callee(node: &SyntaxNode) -> Option<PathExpr<'_>> {
    let callee = CallExpr::from_node(node)?.callee()?;
    if callee.kind != SyntaxKind::PathExpr {
        return None;
    }
    // A bare-angle head is a DIRECT `GenericArgs` child; the `::<T>` turbofish
    // wraps its `GenericArgs` in a `Turbofish` node, so it is never seen here.
    if !child_nodes(callee).any(|n| n.kind == SyntaxKind::GenericArgs) {
        return None;
    }
    let path = PathExpr::from_node(callee)?;
    // A method segment must follow the trait head (`Trait<…>::method`).
    (path.segments().count() >= 2).then_some(path)
}
