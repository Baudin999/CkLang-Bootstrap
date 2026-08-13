//! Actor-declaration CST projections — the `actor Name { … }` head and its
//! body slots (`const`, `spawn` / `despawn` / `http`, `receive<T>`).
//!
//! A child module of [`crate::ast`] (not a sibling) so it can reach the
//! parent's `child_nodes` / `first_ident_token` helpers and the shared
//! [`FnDecl`] projection; split out only to keep `ast.rs` under architectural
//! rule R3's file line-count cap. The bundled-mock [`TestBlock`] projection an
//! actor shares with effects lives in the sibling [`crate::ast::mock`] module
//! and is reached here through the parent's re-exports. Slice N8.

use super::{FnDecl, NameToken, TestBlock, child_nodes, first_ident_token};
use crate::{SyntaxChild, SyntaxNode};
use ck_lex::SyntaxKind;
use ck_span::Span;

/// An `actor Name { … }` declaration (slice N8). The body's slots are
/// projected through dedicated accessors so the resolver walks them without
/// matching `SyntaxKind` itself. Each slot kind has its own thin wrapper
/// downstream:
///
/// - [`TestBlock`] is reused from the test-decl projection (`state { }` lives
///   only in effect/test mock blocks since the §2a `let mut` surface).
/// - [`ActorConst`] is an actor-root `const Name = Expr` (no annotation, no
///   `;` — see [`crate::ast::ActorConst`]).
/// - [`ActorMethodSlot`] wraps the fn-shaped lifecycle slots `fn spawn` /
///   `fn despawn` / `fn http`, all ordinary [`FnDecl`]s recognized by NAME
///   (owner, 2026-07-21) — why those accessors take `src`.
/// - [`ReceiveSlot`] keeps a distinct node kind (`fn? receive<Msg>(pattern)`).
/// - [`FnDecl`] members are actor helper functions, with the de-keyworded
///   lifecycle names excluded by [`Self::helper_fns`].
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

    /// The **provided effect's** name token, for an actor provider
    /// (`actor TodoMem provides TaskStore { … }` → `TaskStore`), or `None` for
    /// an ordinary actor. Same clause node and same head-of-`TypePath` reading
    /// as [`crate::ModuleHeader::provides`] — the two provider forms differ in
    /// what carries the clause, never in the clause itself, so nothing
    /// downstream has to know which one it came from.
    ///
    /// The actor form exists because a provider that needs its own state
    /// cannot be a module: a module-level `let mut` is a parse error, and an
    /// actor's `let mut` bindings ARE its state (`docs/effects.md` · "Module
    /// providers vs actor providers").
    #[must_use]
    pub fn provides(&self) -> Option<NameToken> {
        let clause = child_nodes(self.0).find(|n| n.kind == SyntaxKind::ProvidesClause)?;
        let path = child_nodes(clause).find(|n| n.kind == SyntaxKind::TypePath)?;
        super::first_ident_token(path)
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

    /// The actor's `fn spawn(…) { … }` slot(s), in source order — a de-keyworded
    /// `FnDecl` recognized by name (E0306: at most one, in the resolver).
    pub fn spawn_slots(&self, src: &'a str) -> impl Iterator<Item = ActorMethodSlot<'a>> + '_ {
        self.fn_slots_named(src, LIFECYCLE_SPAWN)
    }

    /// The actor's `fn despawn(…) { … }` slot(s), in source order — a
    /// de-keyworded `FnDecl` recognized by name (E0306: at most one).
    pub fn despawn_slots(&self, src: &'a str) -> impl Iterator<Item = ActorMethodSlot<'a>> + '_ {
        self.fn_slots_named(src, LIFECYCLE_DESPAWN)
    }

    /// The actor's `fn http(…) { … }` slot(s), in source order — a de-keyworded
    /// `FnDecl` recognized by name. Multiple are legal (route-collision later).
    pub fn http_slots(&self, src: &'a str) -> impl Iterator<Item = ActorMethodSlot<'a>> + '_ {
        self.fn_slots_named(src, LIFECYCLE_HTTP)
    }

    /// Every direct-child `FnDecl` whose name equals `name`, as an
    /// [`ActorMethodSlot`] — the one name-recognition law for the fn-shaped
    /// lifecycle slots `{spawn, despawn, http}`.
    fn fn_slots_named(
        &self,
        src: &'a str,
        name: &'static str,
    ) -> impl Iterator<Item = ActorMethodSlot<'a>> + '_ {
        child_nodes(self.0)
            .filter(|n| n.kind == SyntaxKind::FnDecl)
            .filter(move |n| fn_decl_name_is(n, src, name))
            .map(ActorMethodSlot)
    }

    /// The actor's `receive<T>(pattern) { … }` slots, in source order. `receive`
    /// keeps a distinct [`ReceiveSlot`] node (its `<Msg>` generic-argument
    /// binder), so this accessor is node-kind-keyed and needs no `src`.
    pub fn receive_slots(&self) -> impl Iterator<Item = ReceiveSlot<'a>> {
        child_nodes(self.0).filter_map(ReceiveSlot::from_node)
    }

    /// The actor's internal helper `FnDecl`s, in source order. **Excludes** the
    /// de-keyworded lifecycle names `{spawn, despawn, http}` so a lifecycle slot
    /// is not also counted as a helper (the item scope + local numbering stay
    /// identical to the pre-de-keyword model). `receive` is a keyword node, so
    /// it is excluded structurally. Needs `src` to read the names.
    pub fn helper_fns(&self, src: &'a str) -> impl Iterator<Item = FnDecl<'a>> + '_ {
        child_nodes(self.0)
            .filter_map(|n| (n.kind == SyntaxKind::FnDecl).then_some(FnDecl(n)))
            .filter(move |f| !is_lifecycle_fn(f.node(), src))
    }

    /// The underlying CST node — the resolver reaches the `actor` keyword span
    /// through it (the secondary-label target for E0306).
    #[must_use]
    pub const fn node(self) -> &'a SyntaxNode {
        self.0
    }
}

/// The closed set of **de-keyworded** lifecycle-slot names — the ONE place the
/// recognized names live (owner, 2026-07-21). `receive` keeps its keyword node,
/// so it is not here.
const LIFECYCLE_SPAWN: &str = "spawn";
const LIFECYCLE_DESPAWN: &str = "despawn";
const LIFECYCLE_HTTP: &str = "http";
const LIFECYCLE_NAMES: [&str; 3] = [LIFECYCLE_SPAWN, LIFECYCLE_DESPAWN, LIFECYCLE_HTTP];

/// Whether `fn_node`'s declared name equals `name`, read from `src` (the CST
/// stores name spans, not text).
fn fn_decl_name_is(fn_node: &SyntaxNode, src: &str, name: &str) -> bool {
    FnDecl(fn_node).name().is_some_and(|n| n.text(src) == name)
}

/// Whether `fn_node` is one of the de-keyworded lifecycle slots
/// (`spawn` / `despawn` / `http`) — so [`ActorDecl::helper_fns`] can exclude it.
fn is_lifecycle_fn(fn_node: &SyntaxNode, src: &str) -> bool {
    FnDecl(fn_node)
        .name()
        .is_some_and(|n| LIFECYCLE_NAMES.contains(&n.text(src)))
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

/// One function-shaped actor lifecycle slot — the de-keyworded `fn spawn` /
/// `fn despawn` / `fn http` ([`FnDecl`] nodes). This wrapper exposes one
/// slot-facing API (`body()` / `node()` / [`params`](Self::params)) — each
/// carries the same `Block` child and `ParamList`. Slice N8.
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

    /// The slot's declared name token (`spawn` / `despawn` / `http`) — every
    /// fn-shaped slot is a [`FnDecl`], so this delegates to [`FnDecl::name`].
    /// The name span is the slot-fn law's stable key (`register_slot_fn`) and
    /// the E0306 anchor.
    #[must_use]
    pub fn name(&self) -> Option<NameToken> {
        FnDecl(self.0).name()
    }

    /// View the slot as an ordinary [`FnDecl`] — every fn-shaped slot is a
    /// `FnDecl` node (the slot-fn law), so the signature lift, typing, and
    /// driver discovery reuse the top-level-fn machinery on it verbatim.
    #[must_use]
    pub fn as_fn_decl(&self) -> FnDecl<'a> {
        FnDecl(self.0)
    }

    /// The underlying CST node — the resolver reaches the slot's E0306 anchor
    /// (the name `Ident` of the `fn`) and [`crate::bodies`] reaches the
    /// parameter list through it.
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

    /// The `receive` keyword token span — the slot-fn law's stable key for a
    /// receive slot (the analogue of a fn-shaped slot's name-token span). A
    /// receive slot has no name `Ident`, so its minted [`FnId`]
    /// (`register_slot_fn`) and its state-block ownership are keyed here, so the
    /// supervisor's `Actor::receive(msg)` call reaches the same lowered body a
    /// `spawn` slot's `Actor::spawn(…)` call does. `None` for a parser-recovered
    /// slot with no keyword token.
    #[must_use]
    pub fn key_span(&self) -> Option<Span> {
        self.0.children.iter().find_map(|c| match c {
            SyntaxChild::Token(t) if t.kind == SyntaxKind::Receive => Some(t.span),
            _ => None,
        })
    }
}
