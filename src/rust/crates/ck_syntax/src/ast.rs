//! Minimal typed AST projection over the [`SyntaxNode`] CST.
//!
//! The parser emits a raw, untyped `SyntaxNode` tree. Rather than have the
//! name resolver hand-match `SyntaxKind` + child indices (which would scatter
//! CST-shape knowledge across crates and break on every grammar tweak), this
//! module gives typed views over the nodes resolution actually walks.
//!
//! Slice N1 needs only the **declaration heads** — enough to learn each
//! top-level declaration's name and kind — plus the [`ModuleHeader`] for the
//! module's own name. Slice N2 adds [`EffectDecl`] (and its [`EffectOp`]
//! children) for the project-global effect-uniqueness pass. Bodies,
//! parameters, fields, and expressions are *not* projected here; later
//! resolution slices grow this module demand-driven
//! (`docs/impl/resolution/N1-hir-symbol-table.md`).
//!
//! **The name rule.** Every declaration head writes its name as the first
//! direct `Ident` *token* child, immediately after its keyword. Generic
//! parameters, parameter lists, fields, and variants live in nested child
//! *nodes*, never as direct token children, so the first direct `Ident` token
//! is unambiguously the declared name. A malformed declaration (e.g. `fn`
//! with no name — the parser already emitted a diagnostic) has no such token,
//! so [`name`](DeclHead::name) returns `None` and the resolver skips it.

use crate::type_decls::{NewtypeDecl, TypeAliasDecl};
use crate::{SyntaxChild, SyntaxNode, TypeRef};
use ck_lex::SyntaxKind;
use ck_span::Span;

/// The name token of a declaration: its source span. Text is recovered from
/// the original source via [`NameToken::text`] — the CST stores spans, not
/// owned strings, so the projection stays a zero-copy view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NameToken {
    pub span: Span,
}

impl NameToken {
    /// The identifier text, sliced from the source the CST was built from.
    ///
    /// # Panics
    /// Panics if `src` is not the source this node's spans index into (the
    /// span would fall outside `src` or off a UTF-8 boundary). Callers pass
    /// the page source the parse tree was produced from.
    #[must_use]
    pub fn text<'a>(&self, src: &'a str) -> &'a str {
        &src[self.span.start.to_usize()..self.span.end.to_usize()]
    }
}

/// The `mod Name` header that opens every source file. Projected so the
/// resolver can read the module's own name without matching `SyntaxKind`.
#[derive(Debug, Clone, Copy)]
pub struct ModuleHeader<'a>(&'a SyntaxNode);

impl<'a> ModuleHeader<'a> {
    /// View `node` as a module header, or `None` if it is a different node.
    /// A provider module shares this kind — its `provides Effect` clause is a
    /// `ProvidesClause` child of the same `ModuleHeader`, so the name rule
    /// (first direct `Ident` after `mod`) is unchanged.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::ModuleHeader).then_some(Self(node))
    }

    /// The module name token (first direct `Ident`), or `None` if absent.
    #[must_use]
    pub fn name(&self) -> Option<NameToken> {
        first_ident_token(self.0)
    }
}

/// A typed view over one top-level declaration node's head: just its kind and
/// name. The kinds N1 collects — `record`, `data`, `fn`, `const` — plus
/// [`TestDecl`] (a top-level `test fn`, slice N7) and [`ActorDecl`] (an actor
/// declaration, slice N8) each wrap the underlying node so later slices can
/// hang body accessors off them without re-classifying.
#[derive(Debug, Clone, Copy)]
pub enum DeclHead<'a> {
    Record(RecordDecl<'a>),
    Data(DataDecl<'a>),
    Fn(FnDecl<'a>),
    Const(ConstDecl<'a>),
    /// A top-level `test fn Name(…)` — [`TestDecl`] wraps a `test` keyword
    /// plus a nested [`FnDecl`]; the test fn participates in the module's flat
    /// top-level namespace with a `kind: Test` marker that the test runner
    /// filters by (slice N7).
    Test(TestDecl<'a>),
    /// An `actor Name { … }` declaration (slice N8). Actors live in the
    /// module's flat top-level namespace (a collision with a `fn` / `record` /
    /// `data` / `const` / `test fn` is E0304), and their slot bodies are
    /// resolved against the per-actor item scope by [`crate::ast::ActorDecl`]'s
    /// accessors.
    Actor(ActorDecl<'a>),
    /// A `newtype Name<…> composes …` opaque primitive (Q4 carve-up); accessors
    /// in [`crate::type_decls`].
    Newtype(NewtypeDecl<'a>),
    /// A `type Name<…> = TypeExpr` transparent alias (Q4 carve-up); accessors in
    /// [`crate::type_decls`].
    TypeAlias(TypeAliasDecl<'a>),
    /// A `trait Name { … }` declaration (slice `TY4a`). A named top-level item;
    /// `name()` returns the trait name so the resolver collects it like any
    /// other kind.
    Trait(TraitDecl<'a>),
    /// An `impl Trait<Type, …> { … }` block (slice `TY4a`). **Anonymous** — it
    /// enters no symbol table, so [`DeclHead::name`] returns `None` and the
    /// collect walk skips it; the coherence pass reads it through
    /// [`ImplDecl::trait_name`] / [`ImplDecl::self_type_name`] instead.
    Impl(ImplDecl<'a>),
}

impl<'a> DeclHead<'a> {
    /// Classify a top-level node as a declaration head, or `None` for nodes
    /// that are not one of the declaration kinds collected today (module
    /// headers, trivia, error nodes, and not-yet-projected declaration kinds).
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        match node.kind {
            SyntaxKind::RecordDecl => Some(Self::Record(RecordDecl(node))),
            SyntaxKind::DataDecl => Some(Self::Data(DataDecl(node))),
            SyntaxKind::FnDecl => Some(Self::Fn(FnDecl(node))),
            SyntaxKind::ConstDecl => Some(Self::Const(ConstDecl(node))),
            SyntaxKind::TestDecl => Some(Self::Test(TestDecl(node))),
            SyntaxKind::ActorDecl => Some(Self::Actor(ActorDecl(node))),
            SyntaxKind::NewtypeDecl => Some(Self::Newtype(NewtypeDecl::new(node))),
            SyntaxKind::TypeAliasDecl => Some(Self::TypeAlias(TypeAliasDecl::new(node))),
            SyntaxKind::TraitDecl => Some(Self::Trait(TraitDecl(node))),
            SyntaxKind::ImplDecl => Some(Self::Impl(ImplDecl(node))),
            _ => None,
        }
    }

    /// The declared name token (first direct `Ident`), or `None` if the
    /// declaration is malformed and has no name. For a [`TestDecl`] the name
    /// lives on the nested `FnDecl`, not on the wrapper.
    #[must_use]
    pub fn name(&self) -> Option<NameToken> {
        match self {
            Self::Record(d) => d.name(),
            Self::Data(d) => d.name(),
            Self::Fn(d) => d.name(),
            Self::Const(d) => d.name(),
            Self::Test(d) => d.name(),
            Self::Actor(d) => d.name(),
            Self::Newtype(d) => d.name(),
            Self::TypeAlias(d) => d.name(),
            Self::Trait(d) => d.name(),
            // An impl is anonymous: it implements a trait for a type, it does
            // not declare a name. Returning `None` makes the collect walk skip
            // it (the coherence pass reads it separately).
            Self::Impl(_) => None,
        }
    }
}

/// Define a thin declaration-head wrapper with a `name()` accessor. Each is a
/// distinct type (not just `DeclHead`) so later slices attach kind-specific
/// body accessors — `FnDecl::params()`, `RecordDecl::fields()` — here.
macro_rules! decl_wrapper {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy)]
        pub struct $name<'a>(&'a SyntaxNode);

        impl<'a> $name<'a> {
            /// The declared name token (first direct `Ident`), or `None` if
            /// the declaration is malformed and has no name.
            #[must_use]
            pub fn name(&self) -> Option<NameToken> {
                first_ident_token(self.0)
            }
        }
    };
}

decl_wrapper!(/// A `record Name { ... }` declaration head.
    RecordDecl);
decl_wrapper!(/// A `data Name { ... }` declaration head.
    DataDecl);
decl_wrapper!(/// A `fn name(...) { ... }` declaration head.
    FnDecl);
decl_wrapper!(/// A `const NAME: T = expr;` declaration head.
    ConstDecl);
decl_wrapper!(/// A `trait Name { ... }` declaration head. Beyond [`TraitDecl::name`],
    /// the trait body's **fields** project via [`TraitDecl::fields`] — the
    /// trait-field slice's surface, the field set `TY4c` collects and the
    /// `where E is Error { e.hint }` access lookup reads
    /// (`docs/traits.md#trait-fields`). Method signatures are not projected
    /// here yet; method-call sugar (`TY5`) grows that accessor.
    TraitDecl);

impl<'a> TraitDecl<'a> {
    /// The trait's body **fields**, in source order — each a
    /// [`SyntaxKind::RecordField`] slot (`id: u64`), the same node a `record`
    /// body emits. A method-only trait (or an empty body) yields none. The
    /// field set a type takes on via `composes Tr` and the `e.hint`-style
    /// trait-bound field access both read this projection
    /// (`docs/traits.md#trait-fields`).
    pub fn fields(&self) -> impl Iterator<Item = RecordField<'a>> {
        child_nodes(self.0).filter_map(RecordField::from_node)
    }

    /// The trait's body **method signatures**, in source order — each a
    /// [`SyntaxKind::TraitMethod`] node, structurally a [`FnDecl`] minus the
    /// body (`docs/traits.md`). Projected as [`FnDecl`] so the same `name()` /
    /// `params()` / `return_type()` / `generic_params()` accessors a module-level
    /// `fn` uses read a trait method's signature — the parser builds both from
    /// the shared signature productions (`ck_parser::fn_decl`). The method-call
    /// sugar slice (`TY5`) reads this projection to build the trait-method table
    /// it resolves `r.f(…)` against.
    pub fn methods(&self) -> impl Iterator<Item = FnDecl<'a>> {
        child_nodes(self.0)
            .filter(|n| n.kind == SyntaxKind::TraitMethod)
            .map(FnDecl)
    }

    /// The trait's own generic parameters, in source order (`<T>` in
    /// `trait Show<T>`). A bare binder is a type parameter, an annotated one a
    /// value parameter — the same `<T, size: Size>` split every type
    /// declaration's `generic_params()` reads. The method-call sugar slice
    /// (`TY5`) reads these to bind a method's return-type parameter (`-> T`) to
    /// the receiver's type at a call site.
    #[must_use]
    pub fn generic_params(&self) -> Vec<crate::TypeParam<'a>> {
        crate::generic_params(self.0)
    }
}

/// One `name: TypeExpr` field slot — a [`SyntaxKind::RecordField`]. The **one**
/// projection shared by a `record` body field, a named-`data`-variant payload
/// field, and a `trait` body field (`docs/traits.md#trait-fields`), so every
/// consumer reads a field's name and type through one accessor pair regardless
/// of which declaration carries it. An optional `= default` value
/// (`records.md` · field defaults) is read by [`value`](RecordField::value);
/// the shared production accepts it on every field kind, but only `record`
/// fields (and actor `state` fields) give it meaning — N1 diagnoses a default
/// on a `trait` field or a `data` variant payload.
#[derive(Debug, Clone, Copy)]
pub struct RecordField<'a>(&'a SyntaxNode);

impl<'a> RecordField<'a> {
    /// View `node` as a record/trait field, or `None` for a different kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::RecordField).then_some(Self(node))
    }

    /// The field's name token (first direct `Ident`), or `None` if malformed.
    #[must_use]
    pub fn name(&self) -> Option<NameToken> {
        first_ident_token(self.0)
    }

    /// The field's declared type — the [`TypeRef`] after the mandatory `:`.
    /// `None` only on a malformed field the parser already diagnosed
    /// (`E0018` / `E0019`). The type-stage field-set lift consumes this.
    #[must_use]
    pub fn ty(&self) -> Option<TypeRef<'a>> {
        child_nodes(self.0).find_map(TypeRef::from_node)
    }

    // `value()` (the `= default` accessor) lives in `ast::members` alongside the
    // other field-slot projections, to keep this file under R3's line cap.
}

/// An `impl Trait<Type, …> { FnDecl* }` block. Unlike the other declaration
/// heads it is **anonymous** — it names no item — so it carries no `name()`;
/// instead it exposes the two identifiers the coherence pass keys on: the
/// trait being implemented and the implementing (first-argument) type.
#[derive(Debug, Clone, Copy)]
pub struct ImplDecl<'a>(&'a SyntaxNode);

impl<'a> ImplDecl<'a> {
    /// The trait name being implemented — the head identifier of the `impl`'s
    /// leading `TypePath` (`Show` in `impl Show<Point>`). `None` for a
    /// parser-recovered impl missing its trait reference.
    #[must_use]
    pub fn trait_name(&self) -> Option<NameToken> {
        let path = child_nodes(self.0).find(|n| n.kind == SyntaxKind::TypePath)?;
        first_ident_token(path)
    }

    /// The implementing type's name — the head identifier of the **first** type
    /// argument in the `<…>` list (`Point` in `impl Show<Point>`, `MyIterator`
    /// in `impl Iter<MyIterator, u32>`). This is the receiver type the trait
    /// ranges over and the `Type` half of the strict-orphan `(Trait, Type)`
    /// coherence key. `None` for a recovered impl with no type arguments, or a
    /// first argument that is not a nominal type path (e.g. a value argument).
    #[must_use]
    pub fn self_type_name(&self) -> Option<NameToken> {
        let args = child_nodes(self.0).find(|n| n.kind == SyntaxKind::GenericArgs)?;
        let first_ty = child_nodes(args)
            .find(|n| matches!(n.kind, SyntaxKind::TypeExpr | SyntaxKind::UnionType))?;
        let path = child_nodes(first_ty).find(|n| n.kind == SyntaxKind::TypePath)?;
        first_ident_token(path)
    }

    /// Every **type** argument of the impl head's `<…>` list, in source order
    /// (`[Celsius, Fahrenheit]` for `impl Convert<Celsius, Fahrenheit>`; the
    /// first is the implementing type). The method-call resolver (`TY5`) binds
    /// these positionally against the trait's type-parameter vars, so a method
    /// returning a non-primary parameter (`fn into(t: T) -> U`) types concretely.
    /// Value arguments (`12` in `impl Sized<Buf, 12>`) are skipped — the zip is
    /// over type parameters only.
    pub fn type_args(&self) -> impl Iterator<Item = TypeRef<'a>> {
        child_nodes(self.0)
            .find(|n| n.kind == SyntaxKind::GenericArgs)
            .into_iter()
            .flat_map(child_nodes)
            .filter_map(TypeRef::from_node)
    }
}

impl<'a> FnDecl<'a> {
    /// The underlying CST node — the body-resolution projection
    /// (`crate::bodies`) reaches the parameter list and block through it.
    #[must_use]
    pub(crate) const fn node(self) -> &'a SyntaxNode {
        self.0
    }
}

impl<'a> DataDecl<'a> {
    #[must_use]
    pub(crate) const fn node(self) -> &'a SyntaxNode {
        self.0
    }
}

impl<'a> ConstDecl<'a> {
    /// The underlying CST node — the body-resolution projection
    /// (`crate::bodies`) reaches the initializer expression through it.
    #[must_use]
    pub(crate) const fn node(self) -> &'a SyntaxNode {
        self.0
    }
}

/// An `effect Name <Generics>? { EffectOp* }` declaration. Not a [`DeclHead`]:
/// effects do not live in a module's flat top-level namespace — they are
/// project-global, collected by the effect-uniqueness pass (slice N2,
/// `docs/impl/resolution/N2-effect-uniqueness.md`) into a separate table the
/// resolver reaches via the `Project effects` scope level, not module lookup.
#[derive(Debug, Clone, Copy)]
pub struct EffectDecl<'a>(&'a SyntaxNode);

impl<'a> EffectDecl<'a> {
    /// View `node` as an effect declaration, or `None` if it is a different
    /// node kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::EffectDecl).then_some(Self(node))
    }

    /// The effect name token (first direct `Ident`, after `effect`), or `None`
    /// if the declaration is malformed and has no name. A marker effect's
    /// `<Ctx>` binder lives in a nested `GenericParams` node, so the first
    /// direct `Ident` token is unambiguously the effect's own name.
    #[must_use]
    pub fn name(&self) -> Option<NameToken> {
        first_ident_token(self.0)
    }

    /// The effect's operation signatures, in source order. An empty effect
    /// body (the canonical marker effect `effect Alloc<Ctx> { test { … } }`)
    /// yields none.
    pub fn operations(&self) -> impl Iterator<Item = EffectOp<'a>> {
        self.0.children.iter().filter_map(|child| match child {
            SyntaxChild::Node(n) if n.kind == SyntaxKind::EffectOp => Some(EffectOp(n.as_ref())),
            _ => None,
        })
    }

    /// The effect's bundled `test { … }` mock block, if one is present. Every
    /// effect *must* declare one ([effects.md · the test block][1]), but the
    /// parser accepts effects with or without — enforcing the rule is a
    /// resolver-stage concern, not the parser's. N7 walks this accessor.
    ///
    /// [1]: ../../../../docs/effects.md#the-test-block
    #[must_use]
    pub fn test_block(&self) -> Option<TestBlock<'a>> {
        child_nodes(self.0).find_map(TestBlock::from_node)
    }

    /// The effect's underlying CST node — the `effect` keyword span, useful for
    /// pointing diagnostics (like the E0307 secondary label) at the enclosing
    /// effect declaration.
    #[must_use]
    pub const fn node(self) -> &'a SyntaxNode {
        self.0
    }
}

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
/// [`ConstDecl`], an actor-root const has **no type annotation and no `;`**
/// (the slot is inside an actor body, not at a module boundary). The
/// initializer expression is the node after `=`; the resolver lowers it
/// through the N6 body path. Slice N8.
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
/// per [`crate::ast::ActorDecl`]), so the resolver walks them through one
/// wrapper. The leading keyword distinguishes the three at lookup time, not
/// here; this projection exposes only the body shape the resolver lowers.
/// Slice N8.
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

    /// The receive body block.
    #[must_use]
    pub fn body(&self) -> Option<&'a SyntaxNode> {
        child_nodes(self.0).find(|n| n.kind == SyntaxKind::Block)
    }
}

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
/// has a body, unlike an [`EffectOp`] signature), and [`SeedFn`] test-only
/// helpers. Slice N7 lowers this uniformly across both call sites.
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
    /// for the actor-only slot kinds (`SpawnSlot` / `ReceiveSlot` /
    /// `DespawnSlot`) the parser superset-accepts in any test block but the
    /// resolver rejects inside an effect's block.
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
/// analogy with [`ConstDecl`]). Slice N7 lowers its initializer expression
/// via the same N6 body-lowering path everything else uses.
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

    // `ty()` (the declared-type accessor TY6 lifts to check the default) lives
    // in `ast::members` with the other field-slot projections (R3 line cap).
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

/// One `fn Name <Generics>? ( Params ) ReturnType? EffectClause?` operation
/// signature inside an [`EffectDecl`] body. The signature itself (params /
/// return / effect row) is projected when the type stage needs it; N2 reads
/// only the operation's name.
#[derive(Debug, Clone, Copy)]
pub struct EffectOp<'a>(&'a SyntaxNode);

impl EffectOp<'_> {
    /// The operation name token (first direct `Ident`, after `fn`), or `None`
    /// if the operation is malformed and has no name.
    #[must_use]
    pub fn name(&self) -> Option<NameToken> {
        first_ident_token(self.0)
    }
}

/// Find the first direct `Ident` *token* child of `node`. Nested nodes
/// (generic params, param lists, fields, variants) are skipped, so this is
/// the declaration's own name — never a parameter or field name.
pub(crate) fn first_ident_token(node: &SyntaxNode) -> Option<NameToken> {
    node.children.iter().find_map(|child| match child {
        SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident => Some(NameToken { span: t.span }),
        _ => None,
    })
}

/// The direct child *nodes* of `node`, skipping terminal tokens (trivia,
/// keywords, punctuation). Used by the test-block / state-block / effect-decl
/// projections to walk members without dragging in `crate::bodies`.
fn child_nodes(node: &SyntaxNode) -> impl Iterator<Item = &SyntaxNode> {
    node.children.iter().filter_map(|child| match child {
        SyntaxChild::Node(n) => Some(n.as_ref()),
        SyntaxChild::Token(_) => None,
    })
}

// Field / member-access projections (the `RecordDecl` field accessors and the
// `MemberExpr` value form) — a child module so it reaches `RecordDecl`'s tuple
// field and the helpers above, split out for the R3 line-count cap.
mod members;
pub use members::MemberExpr;
pub(crate) use members::composes_clause_names;

#[cfg(test)]
mod tests;
