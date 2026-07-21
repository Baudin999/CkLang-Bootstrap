//! Bundled test/mock-block CST projections — the `test { … }` mock slot and
//! its members (`state { … }`, operation bodies, `seed fn` helpers), plus the
//! top-level `test fn` wrapper.
//!
//! A child module of [`crate::ast`] (not a sibling) so it can reach the
//! parent's `child_nodes` / `first_ident_token` helpers and the shared
//! [`FnDecl`] projection; split out only to keep `ast.rs` under architectural
//! rule R3's file line-count cap. The same `test { … }` block appears inside an
//! [`EffectDecl`](crate::ast::EffectDecl) and an
//! [`ActorDecl`](crate::ast::ActorDecl), and N7 lowers it uniformly across both
//! call sites — so these projections are shared, not actor-specific. Slice N7.

use super::{FnDecl, NameToken, child_nodes, first_ident_token};
use crate::{SyntaxChild, SyntaxNode, TypeRef};
use ck_lex::SyntaxKind;

/// A top-level `test fn Name(…) { … }` declaration. The parser wraps the inner
/// `FnDecl` so the same machinery (params / return type / effect clause /
/// block body) is reused verbatim; this projection unwraps to that inner node.
/// Slice N7.
#[derive(Debug, Clone, Copy)]
pub struct TestDecl<'a>(&'a SyntaxNode);

impl<'a> TestDecl<'a> {
    /// View `node` as a top-level test declaration, or `None` if it is a
    /// different node kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::TestDecl).then_some(Self(node))
    }

    /// The wrapped `fn` declaration — every signature slot and the body live
    /// on it, not on the `TestDecl` wrapper. Malformed test declarations
    /// (`test` without a following `fn`, already diagnosed as E0092 by the
    /// parser) yield `None`.
    #[must_use]
    pub fn inner_fn(self) -> Option<FnDecl<'a>> {
        child_nodes(self.0).find_map(|n| (n.kind == SyntaxKind::FnDecl).then_some(FnDecl(n)))
    }

    /// The declared test-fn name token — the inner `FnDecl`'s name. `None` if
    /// the wrapper is malformed (no `fn` after `test`).
    #[must_use]
    pub fn name(self) -> Option<NameToken> {
        self.inner_fn().and_then(|f| f.name())
    }
}

/// A bundled `test { … }` mock block — the same shape inside an effect
/// declaration and (from slice 29) an actor declaration. The block's members
/// are a [`StateBlock`], operation bodies (full [`FnDecl`] nodes — a test op
/// has a body, unlike an [`EffectOp`](crate::ast::EffectOp) signature), and
/// [`SeedFn`] test-only helpers. Slice N7 lowers this uniformly across both
/// call sites.
#[derive(Debug, Clone, Copy)]
pub struct TestBlock<'a>(&'a SyntaxNode);

impl<'a> TestBlock<'a> {
    /// View `node` as a test block, or `None` if it is a different node kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::TestBlock).then_some(Self(node))
    }

    /// The block's `state { … }` sub-block, if any. The marker effect
    /// `effect Alloc<Ctx> { test { state {} } }` has one with no fields; an
    /// effect that declares no state at all has none.
    #[must_use]
    pub fn state_block(&self) -> Option<StateBlock<'a>> {
        child_nodes(self.0).find_map(StateBlock::from_node)
    }

    /// The block's operation-body `FnDecl`s, in source order. These are full
    /// functions (signature *and* body), not signatures: a test op implements
    /// the surrounding effect/actor surface for the mock.
    pub fn op_fns(&self) -> impl Iterator<Item = FnDecl<'a>> {
        child_nodes(self.0).filter_map(|n| (n.kind == SyntaxKind::FnDecl).then_some(FnDecl(n)))
    }

    /// The block's `seed fn …` helpers, in source order — test-only setup
    /// functions visible only inside this block.
    pub fn seed_fns(&self) -> impl Iterator<Item = SeedFn<'a>> {
        child_nodes(self.0).filter_map(SeedFn::from_node)
    }

    /// Direct child *nodes* matching `kind`. Used by N7's E0307 walk to look
    /// for the actor-only keyword-slot nodes ([`SyntaxKind::SpawnSlot`] /
    /// [`SyntaxKind::ReceiveSlot`]) the parser superset-accepts in any test
    /// block but the resolver rejects inside an effect's block (`despawn` /
    /// `http` are ordinary `fn`s since the actor phase and are no longer
    /// distinguishable slot kinds here).
    pub fn members_of_kind(&self, kind: SyntaxKind) -> impl Iterator<Item = &'a SyntaxNode> {
        child_nodes(self.0).filter(move |n| n.kind == kind)
    }
}

/// A `state { StateField* }` sub-block inside a [`TestBlock`] — the internal
/// mock storage that persists across operation calls within one test. Slice N7.
#[derive(Debug, Clone, Copy)]
pub struct StateBlock<'a>(&'a SyntaxNode);

impl<'a> StateBlock<'a> {
    /// View `node` as a state block, or `None` if it is a different node kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::StateBlock).then_some(Self(node))
    }

    /// The state block's fields, in source order. An empty `state {}` yields
    /// none.
    pub fn fields(&self) -> impl Iterator<Item = StateField<'a>> {
        child_nodes(self.0).filter_map(StateField::from_node)
    }
}

/// One `Ident : TypeExpr = Expr` slot inside a [`StateBlock`]. Unlike a
/// `RecordField`, a state field carries a **mandatory** initial value (by
/// analogy with [`ConstDecl`](crate::ast::ConstDecl)). Slice N7 lowers its
/// initializer expression via the same N6 body-lowering path everything else
/// uses.
#[derive(Debug, Clone, Copy)]
pub struct StateField<'a>(&'a SyntaxNode);

impl<'a> StateField<'a> {
    /// View `node` as a state field, or `None` if it is a different node kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::StateField).then_some(Self(node))
    }

    /// The field's name token (first direct `Ident`), or `None` if malformed.
    #[must_use]
    pub fn name(&self) -> Option<NameToken> {
        first_ident_token(self.0)
    }

    /// The field's declared type — the [`TypeRef`] after the mandatory `:` and
    /// before the `=` default. `None` on a malformed field the parser already
    /// diagnosed. TY6 lifts this to type-check the field's `= default` value.
    #[must_use]
    pub fn ty(&self) -> Option<TypeRef<'a>> {
        child_nodes(self.0).find_map(TypeRef::from_node)
    }

    /// The field's initializer expression — the node after `=`. `None` only if
    /// the parser already diagnosed a missing `=` or value (E0100 / E0048).
    #[must_use]
    pub fn value(&self) -> Option<&'a SyntaxNode> {
        let mut seen_eq = false;
        for child in &self.0.children {
            match child {
                SyntaxChild::Token(t) if t.kind == SyntaxKind::Eq => seen_eq = true,
                SyntaxChild::Node(n) if seen_eq => return Some(n.as_ref()),
                _ => {}
            }
        }
        None
    }
}

/// A `seed fn Name(…) { … }` helper inside a [`TestBlock`] — a test-only setup
/// or inspection helper, visible only inside its enclosing test block. The
/// wrapper marks "this fn is a setup helper" so the test runner runs it before
/// the test body; the inner `FnDecl` carries every signature slot. Slice N7.
#[derive(Debug, Clone, Copy)]
pub struct SeedFn<'a>(&'a SyntaxNode);

impl<'a> SeedFn<'a> {
    /// View `node` as a seed function, or `None` if it is a different node kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::SeedFn).then_some(Self(node))
    }

    /// The wrapped `fn` declaration. `None` if the wrapper is malformed (no
    /// `fn` after `seed`, already diagnosed by the parser).
    #[must_use]
    pub fn inner_fn(self) -> Option<FnDecl<'a>> {
        child_nodes(self.0).find_map(|n| (n.kind == SyntaxKind::FnDecl).then_some(FnDecl(n)))
    }

    /// The seed-fn name token — the inner `FnDecl`'s name. `None` if the
    /// wrapper is malformed.
    #[must_use]
    pub fn name(self) -> Option<NameToken> {
        self.inner_fn().and_then(|f| f.name())
    }
}
