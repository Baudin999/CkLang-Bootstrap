//! The `= intrinsic` body projection for [`crate::ast::FnDecl`].
//!
//! A floor function (`fn name(…) -> Ret = intrinsic`) carries an
//! [`SyntaxKind::IntrinsicBody`] node instead of a `{ … }` `Block`: its body is
//! a backend intrinsic, not CkLang. These two accessors let the resolver ask
//! *"is this an intrinsic body?"* and *"where is its keyword?"* (the E0309
//! registry check, `ck_resolve`). Split out of `bodies.rs` so that file stays
//! under the architectural per-file line cap (R3); the projection is the same
//! `node_of_kind` mechanism the rest of the body accessors use.

use crate::{SyntaxChild, SyntaxKind};
use ck_span::Span;

impl crate::ast::FnDecl<'_> {
    /// Whether this fn's body is the `= intrinsic` form — a floor function
    /// whose body is a backend intrinsic, not CkLang. Distinct from a bodyless
    /// (abstract) `fn`, which carries neither a `Block`
    /// ([`body`](crate::ast::FnDecl::body)) nor an `IntrinsicBody`. The
    /// membership of the fn's qualified name in the closed floor registry is
    /// checked by `ck_resolve` (E0309).
    #[must_use]
    pub fn is_intrinsic(&self) -> bool {
        crate::bodies::node_of_kind(self.node(), SyntaxKind::IntrinsicBody).is_some()
    }

    /// The span of the `intrinsic` keyword in an `= intrinsic` body, for
    /// anchoring the registry diagnostic (E0309). `None` for any other body
    /// shape.
    #[must_use]
    pub fn intrinsic_keyword_span(&self) -> Option<Span> {
        let body = crate::bodies::node_of_kind(self.node(), SyntaxKind::IntrinsicBody)?;
        body.children.iter().find_map(|child| match child {
            SyntaxChild::Token(t) if t.kind == SyntaxKind::Intrinsic => Some(t.span),
            _ => None,
        })
    }
}
