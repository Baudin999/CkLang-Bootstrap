//! Actor-declaration CST projections — the `actor Name { … }` head and its
//! body slots (`const`, `spawn` / `despawn` / `http`, `receive<T>`).
//!
//! A child module of [`crate::ast`] (not a sibling) so it can reach the
//! parent's `child_nodes` / `first_ident_token` helpers and the shared
//! [`FnDecl`] projection; split out only to keep `ast.rs` under architectural
//! rule R3's file line-count cap. The bundled-mock projections an actor shares
//! with effects ([`StateBlock`], [`TestBlock`]) live in the sibling
//! [`crate::ast::mock`] module and are reached here through the parent's
//! re-exports. Slice N8.

use super::{FnDecl, NameToken, StateBlock, TestBlock, child_nodes, first_ident_token};
use crate::{SyntaxChild, SyntaxNode};
use ck_lex::SyntaxKind;

/// An `actor Name { … }` declaration (slice N8). The body's slots are
/// projected through dedicated accessors so the resolver walks them without
/// matching `SyntaxKind` itself. Each slot kind has its own thin wrapper
/// downstream:
///
/// - [`StateBlock`] / [`TestBlock`] are reused from the test-decl projection.
/// - [`ActorConst`] is an actor-root `const Name = Expr` (no annotation, no
///   `;` — see [`crate::ast::ActorConst`]).
/// - [`ActorMethodSlot`] covers the three function-shaped slots (`spawn`,
///   `despawn`, `http`) — their CST shapes are identical at the parser level,
///   only the leading keyword node kind differs.
/// - [`ReceiveSlot`] is the one polymorphic slot (`receive<T>(pattern)`),
///   with its own accessor because its binder is untyped.
/// - [`FnDecl`] members are actor helper functions, reused verbatim.
///
/// The `name()` accessor reads the actor's own identifier (the first direct
/// `Ident` token, immediately after `actor`). Slot members live in nested
/// child nodes, so the name rule is unambiguous.
#[derive(Debug, Clone, Copy)]
pub struct ActorDecl<'a>(&'a SyntaxNode);

impl<'a> ActorDecl<'a> {
    /// View `node` as an actor declaration, or `None` if it is a different
    /// node kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::ActorDecl).then_some(Self(node))
    }

    /// The actor name token (first direct `Ident`, after `actor`), or `None`
    /// if the declaration is malformed and has no name.
    #[must_use]
    pub fn name(&self) -> Option<NameToken> {
        first_ident_token(self.0)
    }

    /// The actor's `state { … }` sub-block, if any. An actor with no `state`
    /// section yields none; a `state {}` with no fields yields `Some` with an
    /// empty field list.
    #[must_use]
    pub fn state_block(&self) -> Option<StateBlock<'a>> {
        child_nodes(self.0).find_map(StateBlock::from_node)
    }

    /// The actor's bundled `test { … }` mock slot, if any. The actor model
    /// requires one, but the parser accepts actors with or without — enforcing
    /// the rule belongs to a later pass. Slice N8 lowers the slot through the
    /// same N7 path the effect-context `test { … }` uses.
    #[must_use]
    pub fn test_block(&self) -> Option<TestBlock<'a>> {
        child_nodes(self.0).find_map(TestBlock::from_node)
    }

    /// The actor's root-level `const Name = Expr` slots, in source order.
    /// These have no type annotation and no `;` (unlike module-level
    /// `ConstDecl`); each lowers its initializer expression via N6.
    pub fn root_consts(&self) -> impl Iterator<Item = ActorConst<'a>> {
        child_nodes(self.0).filter_map(ActorConst::from_node)
    }

    /// The actor's `spawn(…) { … }` slots, in source order. Slot uniqueness
    /// (E0306 — at most one `spawn`) is enforced by the resolver, not here.
    pub fn spawn_slots(&self) -> impl Iterator<Item = ActorMethodSlot<'a>> {
        child_nodes(self.0)
            .filter(|n| n.kind == SyntaxKind::SpawnSlot)
            .map(ActorMethodSlot)
    }

    /// The actor's `despawn(…) { … }` slots, in source order. Like
    /// [`Self::spawn_slots`], at most one is legal (E0306).
    pub fn despawn_slots(&self) -> impl Iterator<Item = ActorMethodSlot<'a>> {
        child_nodes(self.0)
            .filter(|n| n.kind == SyntaxKind::DespawnSlot)
            .map(ActorMethodSlot)
    }

    /// The actor's `http(…) { … }` slots, in source order. Multiple `http`
    /// slots are legal at this stage (route-collision is a later check).
    pub fn http_slots(&self) -> impl Iterator<Item = ActorMethodSlot<'a>> {
        child_nodes(self.0)
            .filter(|n| n.kind == SyntaxKind::HttpSlot)
            .map(ActorMethodSlot)
    }

    /// The actor's `receive<T>(pattern) { … }` slots, in source order.
    /// Per-message-type uniqueness is deferred to a later type-stage check.
    pub fn receive_slots(&self) -> impl Iterator<Item = ReceiveSlot<'a>> {
        child_nodes(self.0).filter_map(ReceiveSlot::from_node)
    }

    /// The actor's internal helper `FnDecl`s, in source order. These are
    /// ordinary functions, reusing the [`FnDecl`] projection verbatim.
    pub fn helper_fns(&self) -> impl Iterator<Item = FnDecl<'a>> {
        child_nodes(self.0).filter_map(|n| (n.kind == SyntaxKind::FnDecl).then_some(FnDecl(n)))
    }

    /// The underlying CST node — the resolver reaches the `actor` keyword span
    /// through it (the secondary-label target for E0306).
    #[must_use]
    pub const fn node(self) -> &'a SyntaxNode {
        self.0
    }
}

/// One `const Name = Expr` slot inside an [`ActorDecl`]. Unlike a module-level
/// [`ConstDecl`](crate::ast::ConstDecl), an actor-root const has **no type
/// annotation and no `;`** (the slot is inside an actor body, not at a module
/// boundary). The initializer expression is the node after `=`; the resolver
/// lowers it through the N6 body path. Slice N8.
#[derive(Debug, Clone, Copy)]
pub struct ActorConst<'a>(&'a SyntaxNode);

impl<'a> ActorConst<'a> {
    /// View `node` as an actor root-const slot, or `None` if it is a different
    /// node kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::ActorConst).then_some(Self(node))
    }

    /// The constant's name token (first direct `Ident`), or `None` if the slot
    /// is malformed.
    #[must_use]
    pub fn name(&self) -> Option<NameToken> {
        first_ident_token(self.0)
    }

    /// The initializer expression (the node after `=`), or `None` if the slot
    /// is malformed (the parser already diagnosed the missing value).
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

/// One function-shaped actor slot — `spawn`, `despawn`, or `http`. All three
/// share one CST shape (`Keyword ParamList ReturnType? EffectClause? Block`,
/// per [`ActorDecl`]), so the resolver walks them through one wrapper. The
/// leading keyword distinguishes the three at lookup time, not here; this
/// projection exposes only the body shape the resolver lowers. Slice N8.
#[derive(Debug, Clone, Copy)]
pub struct ActorMethodSlot<'a>(&'a SyntaxNode);

impl<'a> ActorMethodSlot<'a> {
    /// The slot body block, or `None` if the parser diagnosed a missing body.
    /// Parameters live in a nested [`SyntaxKind::ParamList`] and are projected
    /// by [`Self::params`] (in [`crate::bodies`], alongside [`FnDecl::params`]).
    #[must_use]
    pub fn body(&self) -> Option<&'a SyntaxNode> {
        self.0.children.iter().find_map(|c| match c {
            SyntaxChild::Node(n) if n.kind == SyntaxKind::Block => Some(n.as_ref()),
            _ => None,
        })
    }

    /// The underlying CST node — the resolver reaches the leading slot keyword
    /// span (the E0306 primary-target) through it, and [`crate::bodies`]
    /// reaches the parameter list through it.
    #[must_use]
    pub const fn node(self) -> &'a SyntaxNode {
        self.0
    }
}

/// A `receive<T>(pattern) { … }` slot inside an [`ActorDecl`]. Unlike the
/// three function-shaped slots, the binder is a single untyped pattern (the
/// message type is the generic argument `T`), so `receive` has its own
/// projection. Per-message-type uniqueness is a later type-stage check.
/// Slice N8.
#[derive(Debug, Clone, Copy)]
pub struct ReceiveSlot<'a>(&'a SyntaxNode);

impl<'a> ReceiveSlot<'a> {
    /// View `node` as a receive slot, or `None` if it is a different node
    /// kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::ReceiveSlot).then_some(Self(node))
    }

    /// The message-binder pattern — the first child node after the
    /// `GenericArgs`. The pattern binds a single name (or `_`) into the slot
    /// body's outermost scope frame; the binder's type is the generic
    /// argument, resolved by a later type stage.
    #[must_use]
    pub fn pattern(&self) -> Option<&'a SyntaxNode> {
        child_nodes(self.0)
            .find(|n| n.kind != SyntaxKind::GenericArgs && n.kind != SyntaxKind::Block)
    }

    /// The `<T>` message-type argument list (a [`SyntaxKind::GenericArgs`]
    /// node). The type checker lifts its one `TypeExpr` into the slot's
    /// message type — the entry this actor contributes to the send-check
    /// receive set (slice `MA2c`). `None` for a malformed slot the parser
    /// already diagnosed.
    #[must_use]
    pub fn generic_args(&self) -> Option<&'a SyntaxNode> {
        child_nodes(self.0).find(|n| n.kind == SyntaxKind::GenericArgs)
    }

    /// The receive body block.
    #[must_use]
    pub fn body(&self) -> Option<&'a SyntaxNode> {
        child_nodes(self.0).find(|n| n.kind == SyntaxKind::Block)
    }

    /// The slot's declared return type — the [`crate::TypeRef`] after `->`,
    /// or `None` when the `-> Ret` clause is omitted (read as `Unit`, the
    /// `FnDecl::return_type` convention). `MA3c-1` reads it to shape the
    /// hoisted handler's emitted signature.
    #[must_use]
    pub fn return_type(&self) -> Option<crate::TypeRef<'a>> {
        let ret = child_nodes(self.0).find(|n| n.kind == SyntaxKind::ReturnType)?;
        ret.children.iter().find_map(|child| match child {
            SyntaxChild::Node(n) => crate::TypeRef::from_node(n.as_ref()),
            SyntaxChild::Token(_) => None,
        })
    }

    /// The underlying CST node — the resolver reaches the `receive` keyword
    /// span through it (the source anchor for the ambient `sender` binder).
    #[must_use]
    pub const fn node(self) -> &'a SyntaxNode {
        self.0
    }
}
