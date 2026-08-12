//! The desugar's **raw-CST access layer** and the one §2a binder law that reads
//! patterns through it. Split from `desugar.rs` for the R3 file-LoC cap.
//!
//! These walk `SyntaxNode`/`SyntaxChild` by hand rather than through a
//! projection (`ck_syntax`'s typed views): the desugar predates every
//! projection layer, and it is the one pass that runs *before* the CST is
//! re-parsed, so it sees shapes no later stage does. Everything here is
//! `pub(super)` — the parent re-exports what `rewrite.rs` and `lifecycle.rs`
//! reach for, so the two submodules keep saying `super::child_nodes` and the
//! move is invisible to them.

use ck_diag::Diagnostic;
use ck_lex::SyntaxKind;
use ck_span::Span;
use ck_syntax::{SyntaxChild, SyntaxNode};

pub(super) fn child_nodes(node: &SyntaxNode) -> impl Iterator<Item = &SyntaxNode> {
    node.children.iter().filter_map(|c| match c {
        SyntaxChild::Node(n) => Some(n.as_ref()),
        SyntaxChild::Token(_) => None,
    })
}

pub(super) fn child_node_of(node: &SyntaxNode, kind: SyntaxKind) -> Option<&SyntaxNode> {
    child_nodes(node).find(|n| n.kind == kind)
}

pub(super) fn child_token_span(node: &SyntaxNode, kind: SyntaxKind) -> Option<Span> {
    node.children.iter().find_map(|c| match c {
        SyntaxChild::Token(t) if t.kind == kind => Some(t.span),
        _ => None,
    })
}

pub(super) fn has_child_token(node: &SyntaxNode, kind: SyntaxKind) -> bool {
    child_token_span(node, kind).is_some()
}

pub(super) fn text(src: &str, span: Span) -> &str {
    src.get(span.start.to_usize()..span.end.to_usize())
        .unwrap_or("")
}

pub(super) fn node_text<'a>(src: &'a str, node: &SyntaxNode) -> &'a str {
    text(src, node.span)
}

/// The first direct `Ident` token's text (a declaration's name slot).
pub(super) fn first_ident<'a>(src: &'a str, node: &SyntaxNode) -> Option<&'a str> {
    child_token_span(node, SyntaxKind::Ident).map(|s| text(src, s))
}

/// The single bare identifier of a `PathExpr` — exactly one `Ident` segment,
/// no turbofish / generic-argument suffix. `None` for a qualified path
/// (`Mod::f`), a specialized head (`f::<T>`), or a non-path node.
pub(super) fn bare_path_ident<'a>(src: &'a str, node: &SyntaxNode) -> Option<&'a str> {
    if node.kind != SyntaxKind::PathExpr {
        return None;
    }
    let idents: Vec<Span> = node
        .children
        .iter()
        .filter_map(|c| match c {
            SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident => Some(t.span),
            _ => None,
        })
        .collect();
    let has_suffix = child_nodes(node)
        .any(|n| matches!(n.kind, SyntaxKind::Turbofish | SyntaxKind::GenericArgs));
    match (idents.as_slice(), has_suffix) {
        ([one], false) => Some(text(src, *one)),
        _ => None,
    }
}

/// The head (first) `Ident` segment of a `PathExpr`, span + text. A binding
/// read may carry a postfix coercion that parses path-shaped (`index::u64` is
/// a two-segment `PathExpr` until semantics splits value from type), so the
/// binding rewrite keys on the HEAD segment, not the whole path.
pub(super) fn path_head_ident<'a>(src: &'a str, node: &SyntaxNode) -> Option<(Span, &'a str)> {
    if node.kind != SyntaxKind::PathExpr {
        return None;
    }
    node.children.iter().find_map(|c| match c {
        SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident => Some((t.span, text(src, t.span))),
        _ => None,
    })
}

/// Every identifier a pattern subtree binds (its `IdentPattern` idents) — the
/// shadow set a `match` arm / `let` / lambda / `for` introduces.
/// Every name `node`'s pattern binds, in **source order**, each once.
///
/// The container must never become a `HashSet` again (owner mandate: "the
/// binaries need to be byte comparable"), and the order is still what this
/// function promises — but note what changed underneath that promise.
///
/// It USED to have three order-critical callers that took the FIRST element and
/// spliced it into generated CkLang source text: the actor-scope `let mut` field
/// name, a `receive` slot's parameter name, and the child handle the deleted
/// root pump drained through. A hash-ordered pick there did not merely reorder
/// output — it named a different variable, so one file compiled to two different
/// working programs depending on the process's `RandomState` seed.
///
/// **All three are gone** (the third with the pump itself — an actor is driven
/// by its own tick now, so no generated text reads a spawner's handle). Taking
/// the first of several was deterministic but
/// still wrong: the pattern binds names the site cannot carry, which is an
/// authoring mistake, so those sites now ask [`sole_binder`] for the pattern's
/// own binder and raise **E0312** when there isn't exactly one. Byte
/// comparability is therefore enforced by construction — nothing anywhere picks
/// one name out of several — rather than by this function's ordering.
///
/// What remains here is `rewrite.rs`'s shadowing scopes, which collect into a
/// `HashSet` themselves and genuinely do not care about order. The `Vec` and its
/// gate (`a_patterns_binders_come_back_in_source_order_under_every_hasher_seed`)
/// stay anyway: they cost nothing, and they keep the next caller that DOES need a
/// deterministic sequence from re-acquiring the hazard silently.
pub(super) fn pattern_binders(src: &str, node: &SyntaxNode, out: &mut Vec<String>) {
    if node.kind == SyntaxKind::IdentPattern
        && let Some(name) = first_ident(src, node)
        && !out.iter().any(|seen| seen == name)
    {
        out.push(name.to_owned());
    }
    for child in child_nodes(node) {
        pattern_binders(src, child, out);
    }
}

/// The ONE name a §2a desugar site consumes from a binding pattern — `Some` only
/// for a **plain binder**, `x` or `x: T`.
///
/// TWO sites splice that name into generated CkLang source — the actor-scope
/// `let mut` field name and a `receive` slot's parameter name — and each can
/// carry exactly one. (A third, the child-start `let`'s binder, went with the
/// root pump that read it.) A destructuring pattern is therefore an
/// authoring mistake at those positions, in any of its three directions — and the
/// CST shape distinguishes them structurally, without counting:
///
/// | written | pattern CST | today, un-diagnosed |
/// |---|---|---|
/// | `x: T` | `TypeAssertPattern[IdentPattern, TypeExpr]` | the legal form |
/// | `P(a, b): T` | `TypeAssertPattern[ConsPattern, …]`, binds 2 | the whole pattern text is spliced verbatim → a 20-error parse cascade on GENERATED source (probed) |
/// | `P(a): T` | `TypeAssertPattern[ConsPattern, …]`, binds 1 | same splice — a count-based check would MISS this one |
/// | `P { x, y }: T` | `TypeAssertPattern[…]`, binds 0 (puns are bare `Ident` tokens, not `IdentPattern` nodes) | the construct is **silently dropped** (probed) |
///
/// So the rule is "the pattern IS the binder", not "the pattern binds one name":
/// the one-binder-but-nested row shows a count is not enough. Callers turn `None`
/// into **E0312**; [`pattern_binders`] stays the order-preserving collector the
/// membership-only callers (`rewrite.rs`'s shadow scopes) share.
pub(super) fn sole_binder(src: &str, pattern: &SyntaxNode) -> Option<String> {
    let binder = match pattern.kind {
        SyntaxKind::IdentPattern => pattern,
        SyntaxKind::TypeAssertPattern => child_nodes(pattern).next()?,
        _ => return None,
    };
    if binder.kind != SyntaxKind::IdentPattern {
        return None;
    }
    first_ident(src, binder).map(str::to_owned)
}

/// The one E0312 diagnostic, built per site: `what` names the slot the binder
/// feeds and `remedy` shows the shape to write. One code across the two sites —
/// the law ("this position consumes exactly one written name") and the fix ("write
/// one plain name") are identical; only the noun changes.
pub(super) fn destructuring_binder_error(
    what: &str,
    remedy: &str,
    pattern: &SyntaxNode,
) -> Diagnostic {
    Diagnostic::error(
        "E0312",
        format!(
            "{what} must be a single plain binder (`x` or `x: T`), never a destructuring \
             pattern — the §2a actor desugar splices that ONE name into generated source, so \
             there is no name to splice when the pattern binds none, and no way to choose when \
             it binds several. Write {remedy}"
        ),
        pattern.span,
    )
}
