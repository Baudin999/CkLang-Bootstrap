//! The actor block's **collected parts** — the actor-scope `let mut` bindings
//! that become the state record's fields, and the page-local `data` roster the
//! single-segment message-type qualifier consults. Split from `desugar.rs` for
//! the R3 file-LoC cap; both are pure structural reads over the written CST.

use ck_diag::Diagnostic;
use ck_lex::SyntaxKind;
use ck_syntax::{SyntaxChild, SyntaxNode};

use super::{
    Binding, child_nodes, destructuring_binder_error, first_ident, has_child_token, node_text,
    sole_binder,
};

/// Collect the actor-scope `let mut` bindings (§2's surface). A non-`mut`
/// `let` at actor scope is refused honestly — actor state is mutable by
/// definition (`plan_actor_state.md` §2); an un-annotated binder violates
/// manifest typing (every type visible in the syntax).
pub(super) fn collect_bindings(
    src: &str,
    actor: &SyntaxNode,
    diags: &mut Vec<Diagnostic>,
) -> Vec<Binding> {
    let mut out = Vec::new();
    for node in child_nodes(actor).filter(|n| n.kind == SyntaxKind::LetStmt) {
        if !has_child_token(node, SyntaxKind::Mut) {
            diags.push(Diagnostic::error(
                "E0307",
                "an actor-scope binding must be `let mut` — it is the actor's persistent state \
                 (plan_actor_state.md §2)"
                    .to_owned(),
                node.span,
            ));
            continue;
        }
        let pattern = child_nodes(node).next();
        let value = node
            .children
            .iter()
            .skip_while(|c| !matches!(c, SyntaxChild::Token(t) if t.kind == SyntaxKind::Eq))
            .find_map(|c| match c {
                SyntaxChild::Node(n) => Some(n.as_ref()),
                SyntaxChild::Token(_) => None,
            });
        let (Some(pattern), Some(value)) = (pattern, value) else {
            continue; // parser-recovered; already diagnosed
        };
        if pattern.kind != SyntaxKind::TypeAssertPattern {
            diags.push(Diagnostic::error(
                "E0307",
                "an actor-scope `let mut` binding needs a written type (`let mut x: T = e;`) — \
                 manifest typing"
                    .to_owned(),
                node.span,
            ));
            continue;
        }
        // The pattern becomes a FIELD of the desugared state record, so it must
        // be a plain binder: a destructuring pattern would splice its whole text
        // into the record (E0312 — `sole_binder`).
        let Some(name) = sole_binder(src, pattern) else {
            diags.push(destructuring_binder_error(
                "an actor-scope `let mut` binding",
                "`let mut <name>: T = <init>;` — the binder becomes a field of the actor's \
                 state record",
                pattern,
            ));
            continue;
        };
        out.push(Binding {
            name,
            field_text: node_text(src, pattern).trim().to_owned(),
            init_text: node_text(src, value).trim().to_owned(),
        });
    }
    out
}

/// The page-local `data` roster: variant name → parent `data` name, read
/// structurally off the page CST (raw nodes, the desugar's own access style).
/// The single-segment message-type qualifier above consults it; a page with
/// no `data` declarations yields an empty map.
pub(super) fn variant_parents(
    src: &str,
    tree: &SyntaxNode,
) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    for decl in child_nodes(tree).filter(|n| n.kind == SyntaxKind::DataDecl) {
        let Some(parent) = first_ident(src, decl) else {
            continue;
        };
        for variant in child_nodes(decl).filter(|n| n.kind == SyntaxKind::DataVariant) {
            if let Some(v) = first_ident(src, variant) {
                out.insert(v.to_owned(), parent.to_owned());
            }
        }
    }
    out
}
