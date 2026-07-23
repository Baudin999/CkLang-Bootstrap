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

use ck_hir::Interner;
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

/// The callee [`PathExpr`] of a **bare** qualified trait call `Trait::method(a)`
/// — the same data-last dispatch as [`qualified_trait_call_callee`] but with the
/// trait's type parameter INFERRED from the argument types rather than pinned by
/// an explicit `<Args>` head (the turbofish is discarded either way; coherence
/// keys on the operands). `None` unless `node` is a `CallExpr` whose callee is a
/// two-segment path with NO `GenericArgs` (that shape is the turbofish form) AND
/// whose head names a **declared trait** in the interner's closure-global roster.
/// That last check is the one bit of resolution this shape needs: it is what
/// tells `Show::show` (a trait) apart from `Log::info` (an effect) or
/// `Bytes::copy` (a module), which are syntactically identical. Interning the
/// head is idempotent, so the `&mut Interner` never mints a fresh symbol here.
pub(crate) fn bare_trait_call_callee<'a>(
    node: &'a SyntaxNode,
    src: &str,
    interner: &mut Interner,
) -> Option<PathExpr<'a>> {
    let callee = CallExpr::from_node(node)?.callee()?;
    if callee.kind != SyntaxKind::PathExpr {
        return None;
    }
    // A `<Args>` head is the turbofish form ([`qualified_trait_call_callee`]);
    // the bare form carries none.
    if child_nodes(callee).any(|n| n.kind == SyntaxKind::GenericArgs) {
        return None;
    }
    let path = PathExpr::from_node(callee)?;
    let segments: Vec<_> = path.segments().collect();
    // `Trait::method` — exactly the trait head and its method (a trait is named
    // bare, never module-qualified, so a longer path is some other surface).
    let [head, _method] = segments.as_slice() else {
        return None;
    };
    let head_sym = interner.intern(head.text(src));
    interner.trait_id(head_sym).map(|_| path)
}
