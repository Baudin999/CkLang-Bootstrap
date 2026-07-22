//! The `state`-keyword value forms — split out of [`super`] (`bodies/mod.rs`)
//! to keep it under the R3 per-file line cap, the `lower/with_lower` precedent;
//! an `impl BodyResolver` block over the same struct (a child module reaches
//! the struct's internals).
//!
//! `state` is "global" for the actor (owner, 2026-07-22): reachable as a value
//! from any slot body. Name resolution anchors each `state.field` read and each
//! `state with mut { f: v }` override name at its USE span to the actor's
//! state-field local; the desugar to that bare target is the HIR lowering's job
//! (`lower::with_lower` / `lower::lower_member`).

use ck_hir::Resolution;
use ck_syntax::{MemberExpr, NameToken, RecordExpr, SyntaxKind, SyntaxNode, WithMutExpr};

use super::{BodyResolver, unresolved_name};

impl BodyResolver<'_> {
    /// Resolve the two `state`-keyword value forms: `state.field` anchors
    /// `field` to the actor's state-field local, and `state with mut { f: v, … }`
    /// anchors each override name the same way (its `v`alues resolve as ordinary
    /// expressions). Returns whether `node` was one of these forms — so the
    /// generic walk skips it (the `state` keyword itself binds nothing).
    pub(super) fn resolve_state_form(&mut self, node: &SyntaxNode) -> bool {
        // `state.field`
        if let Some(member) = MemberExpr::from_node(node)
            && member.receiver().map(|r| r.kind) == Some(SyntaxKind::StateExpr)
        {
            if let Some(name) = member.field_name() {
                self.resolve_state_field(name);
            }
            return true;
        }
        // `state with mut { f: v, … }`
        if let Some(wm) = WithMutExpr::from_node(node)
            && wm.target().map(|t| t.kind) == Some(SyntaxKind::StateExpr)
        {
            if let Some(rec) = wm.value().and_then(RecordExpr::from_node) {
                for field in rec.fields() {
                    if let Some(name) = field.name() {
                        self.resolve_state_field(name);
                    }
                    if let Some(value) = field.value() {
                        self.resolve_expr(value);
                    }
                }
            }
            return true;
        }
        false
    }

    /// Anchor a `state.field` read / `with mut` override name at its use span to
    /// the actor's state-field local (the item-scope binding), or emit the
    /// ordinary unresolved-name diagnostic if no such field is in scope.
    fn resolve_state_field(&mut self, name: NameToken) {
        let text = name.text(self.src);
        let sym = self.interner.intern(text);
        let resolution = match self.lookup_local(sym) {
            Some(local) => Resolution::Local(local),
            None => {
                self.diagnostics.push(unresolved_name(text, name.span));
                Resolution::Unresolved
            }
        };
        self.resolutions.insert(name.span, resolution);
    }
}
