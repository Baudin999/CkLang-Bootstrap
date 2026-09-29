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

    /// The **provided effect's** name token, for a provider module
    /// (`mod StdoutLog provides Log` → `Log`), or `None` for a regular module
    /// with no `provides` clause. Reads the head identifier of the
    /// [`SyntaxKind::ProvidesClause`]'s [`SyntaxKind::TypePath`] — the effect
    /// reference's first segment, the same shape an `impl`'s trait reference
    /// takes (`ImplDecl::trait_name`). A multi-segment effect path keeps only
    /// the head (no nested effect paths exist today); the marker effect's
    /// optional `<Ctx>` lives in a sibling `GenericArgs` node, so the first
    /// `Ident` is unambiguously the effect's own name. The provider-table pass
    /// (`ck_resolve::collect_project_providers`) reads this to bind each
    /// provider module to the effect it implements
    /// (`docs/impl/resolution/C2-provider-table.md`).
    #[must_use]
    pub fn provides(&self) -> Option<NameToken> {
        let clause = child_nodes(self.0).find(|n| n.kind == SyntaxKind::ProvidesClause)?;
        let path = child_nodes(clause).find(|n| n.kind == SyntaxKind::TypePath)?;
        first_ident_token(path)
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
            SyntaxKind::TestDecl => TestDecl::from_node(node).map(Self::Test),
            SyntaxKind::ActorDecl => ActorDecl::from_node(node).map(Self::Actor),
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

    /// The trait's body **const members**, in source order — each a
    /// [`SyntaxKind::TraitConst`] slot (`const markers: List<Marker, 4>`), a
    /// required compile-time slot with a mandatory type and no initializer, the
    /// compile-time sibling of a trait field (`plan_literals` §2). A type
    /// implementing the trait supplies each value in its `impl` via an
    /// [`ImplConst`]; the `LiteralClaims` settle pass that consumes them is a
    /// later slice.
    pub fn consts(&self) -> impl Iterator<Item = TraitConst<'a>> {
        child_nodes(self.0).filter_map(TraitConst::from_node)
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

/// One `const Name : TypeExpr` trait const member — a [`SyntaxKind::TraitConst`]
/// node (`plan_literals` §2). A required compile-time slot: a mandatory type and
/// **no** initializer, the compile-time sibling of a trait [`RecordField`]. The
/// value is supplied per implementing type by an [`ImplConst`].
#[derive(Debug, Clone, Copy)]
pub struct TraitConst<'a>(&'a SyntaxNode);

impl<'a> TraitConst<'a> {
    /// View `node` as a trait const member, or `None` for a different kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::TraitConst).then_some(Self(node))
    }

    /// The const's name token (first `Ident`), or `None` if malformed.
    #[must_use]
    pub fn name(&self) -> Option<NameToken> {
        first_ident_token(self.0)
    }

    /// The const's declared type — the [`TypeRef`] after the mandatory `:`.
    /// `None` only on a malformed slot the parser already diagnosed.
    #[must_use]
    pub fn ty(&self) -> Option<TypeRef<'a>> {
        child_nodes(self.0).find_map(TypeRef::from_node)
    }
}

/// One `const Name (: TypeExpr)? = Expr` impl const member — a
/// [`SyntaxKind::ImplConst`] node (`plan_literals` §2) supplying a trait's
/// [`TraitConst`] slot. An optional type annotation and a mandatory initializer
/// expression. The initializer is resolved as an ordinary self-contained body
/// (like a module `const`); its `LiteralClaims`-settle consumption is a later
/// slice.
#[derive(Debug, Clone, Copy)]
pub struct ImplConst<'a>(&'a SyntaxNode);

impl<'a> ImplConst<'a> {
    /// View `node` as an impl const member, or `None` for a different kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::ImplConst).then_some(Self(node))
    }

    /// The const's name token (first `Ident`), or `None` if malformed.
    #[must_use]
    pub fn name(&self) -> Option<NameToken> {
        first_ident_token(self.0)
    }

    /// The const's optional declared type — the [`TypeRef`] before `=`, or
    /// `None` when the annotation is omitted (the trait slot fixes the type).
    /// The initializer is [`value`](ImplConst::value) (in `ast::members`).
    #[must_use]
    pub fn ty(&self) -> Option<TypeRef<'a>> {
        child_nodes(self.0).find_map(TypeRef::from_node)
    }
}

/// An `impl Trait<Type, …> { FnDecl* }` block. Unlike the other declaration
/// heads it is **anonymous** — it names no item — so it carries no `name()`;
/// instead it exposes the two identifiers the coherence pass keys on: the
/// trait being implemented and the implementing (first-argument) type.
#[derive(Debug, Clone, Copy)]
pub struct ImplDecl<'a>(&'a SyntaxNode);

impl<'a> ImplDecl<'a> {
    /// The underlying CST node. An impl **head is a binding site** — it
    /// introduces the size binders its methods then spell (`n` in
    /// `impl Collection<List<Int, n>, Int>`) — so the type stage reads the head's
    /// argument list through here to collect them, exactly as it reads a `<…>`
    /// list off any other declaration.
    #[must_use]
    pub const fn node(self) -> &'a SyntaxNode {
        self.0
    }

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

    /// The impl body's **methods**, in source order — each a full
    /// [`SyntaxKind::FnDecl`] node (an impl method is structurally identical to
    /// a free function: signature plus a block-balanced or `= expr` body, per
    /// `ck_parser::impl_decl`). Projected as [`FnDecl`] so the same `name()` /
    /// `params()` / `return_type()` / `body()` accessors a top-level `fn` uses
    /// read an impl method (T-1b: impl methods join the ordinary `FnId` spine).
    pub fn methods(&self) -> impl Iterator<Item = FnDecl<'a>> {
        child_nodes(self.0)
            .filter(|n| n.kind == SyntaxKind::FnDecl)
            .map(FnDecl)
    }

    /// The impl body's **const members**, in source order — each a
    /// [`SyntaxKind::ImplConst`] node (`const markers = [ … ]`) supplying a
    /// trait's [`TraitConst`] slot (`plan_literals` §2). The body-resolution pass
    /// resolves each initializer as an ordinary self-contained expression body
    /// (like a module `const`); the `LiteralClaims` settle pass that consumes
    /// the values is a later slice.
    pub fn consts(&self) -> impl Iterator<Item = ImplConst<'a>> {
        child_nodes(self.0).filter_map(ImplConst::from_node)
    }
}

impl<'a> FnDecl<'a> {
    /// The underlying CST node — the body-resolution projection
    /// (`crate::bodies`) reaches the parameter list and block through it.
    #[must_use]
    pub(crate) const fn node(self) -> &'a SyntaxNode {
        self.0
    }

    /// The [`SyntaxKind::RecBound`] marker node (`rec<N>`), if this fn declares
    /// a recursion-depth bound. `None` for a plain `fn` (depth 0 — one frame).
    fn rec_bound(self) -> Option<&'a SyntaxNode> {
        self.0.children.iter().find_map(|child| match child {
            SyntaxChild::Node(n) if n.kind == SyntaxKind::RecBound => Some(n.as_ref()),
            _ => None,
        })
    }

    /// The declared recursion depth `N` from a `rec<N>` marker (`fn rec<10> fib`
    /// ⇒ `Some(10)`), or `None` for a plain non-recursive `fn` (depth 0). `N`
    /// bounds re-entries: the fn reserves `N + 1` stack frames (FS5.2,
    /// `docs/impl/memory-model/arenas.md`). A malformed marker the parser already
    /// diagnosed (E0121, no integer) reads `None`.
    #[must_use]
    pub fn recursion_depth(self, src: &str) -> Option<u64> {
        let bound = self.rec_bound()?;
        bound.children.iter().find_map(|child| match child {
            SyntaxChild::Token(t) if t.kind == SyntaxKind::IntLit => {
                let text = &src[t.span.start.to_usize()..t.span.end.to_usize()];
                let cleaned: String = text.chars().filter(|c| *c != '_').collect();
                cleaned.parse().ok()
            }
            _ => None,
        })
    }

    /// The source span of the `rec` keyword in a `rec<N>` marker, for pointing a
    /// diagnostic (E0902, `rec` on a non-recursive fn) at the marker itself.
    /// `None` for a plain `fn`.
    #[must_use]
    pub fn rec_keyword_span(self) -> Option<Span> {
        let bound = self.rec_bound()?;
        bound.children.iter().find_map(|child| match child {
            SyntaxChild::Token(t) if t.kind == SyntaxKind::Rec => Some(t.span),
            _ => None,
        })
    }

    /// The `effect A, B` row this declaration writes — one [`NameToken`] per
    /// entry, in source order. Empty when the declaration wrote no row.
    ///
    /// A row is the author's claim about the effects the body incurs
    /// **directly**; the entries are what that claim is made of. This projects
    /// them and nothing more: whether an entry DENOTES a declared effect is
    /// `ck_resolve`'s E0506, and whether the claim is TRUE is the effect
    /// graph's E0413 / E0509.
    #[must_use]
    pub fn effect_row(self) -> Vec<NameToken> {
        effect_row_of(self.0)
    }
}

/// The `effect` row entries written directly on `node`, in source order.
///
/// **The one place that knows a row's syntactic shape.** A row hangs off four
/// declaration forms — a `fn`, an actor `receive` slot, a trait method, an
/// effect operation — and the parser wraps all four in the same
/// [`SyntaxKind::EffectClause`] node ([`ck_parser`]'s `parse_effect_clause`),
/// so one reader serves them all and a new row position inherits it for free.
/// Before this, each caller re-derived the clause by hand, which is three
/// chances for the four forms to drift apart.
///
/// Returns the clause's `Ident` tokens: the `effect` keyword and the separating
/// commas are structure, not entries. A parser-recovered clause that never got
/// its identifier (E0034) contributes nothing rather than an empty-span entry.
#[must_use]
pub fn effect_row_of(node: &SyntaxNode) -> Vec<NameToken> {
    node.children
        .iter()
        .filter_map(|child| match child {
            SyntaxChild::Node(n) if n.kind == SyntaxKind::EffectClause => Some(n.as_ref()),
            _ => None,
        })
        .flat_map(|clause| {
            clause.children.iter().filter_map(|child| match child {
                SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident => {
                    Some(NameToken { span: t.span })
                }
                _ => None,
            })
        })
        .collect()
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
    /// effect *must* declare one, but the parser accepts effects with or
    /// without — enforcing the rule is a resolver-stage concern, not the
    /// parser's. That enforcement now exists: `ck_resolve::effects` reads this
    /// accessor on every declaration and refuses a `None` with **E0510**
    /// (cell `effect_declaration_without_a_test_block`). N7 walks it too, for
    /// the bodies inside a block that IS present.
    ///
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

/// One `fn Name <Generics>? ( Params ) ReturnType? EffectClause?` operation
/// signature inside an [`EffectDecl`] body. The signature itself (params /
/// return / effect row) is projected when the type stage needs it; N2 reads
/// only the operation's name.
#[derive(Debug, Clone, Copy)]
pub struct EffectOp<'a>(&'a SyntaxNode);

impl<'a> EffectOp<'a> {
    /// The operation name token (first direct `Ident`, after `fn`), or `None`
    /// if the operation is malformed and has no name.
    #[must_use]
    pub fn name(&self) -> Option<NameToken> {
        first_ident_token(self.0)
    }

    /// The operation's signature projected as a [`FnDecl`], the way
    /// [`TraitDecl::methods`] projects a bodyless trait method: the parser
    /// builds both from the shared signature productions, so `params()`,
    /// `return_type()` and `generic_params()` read an operation exactly as
    /// they read a module `fn`. `body()` is `None`.
    #[must_use]
    pub const fn signature(self) -> FnDecl<'a> {
        FnDecl(self.0)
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

// Actor-declaration projections (`actor` head + its `const` / `fn spawn` /
// `despawn` / `http` / `receive` slots) — a child module reaching the helpers
// above and the shared `FnDecl` / mock-block projections, split out for the R3
// line-count cap. Slice N8.
mod actors;
pub use actors::{ActorConst, ActorDecl, ActorMethodSlot, ReceiveSlot};

// Bundled test/mock-block projections (`test fn`, `test { … }`, `state { … }`,
// `seed fn`) shared by effect and actor declarations — a child module reaching
// the helpers above, split out for the R3 line-count cap. Slice N7.
mod mock;
pub use mock::{SeedFn, StateBlock, StateField, TestBlock, TestDecl};

#[cfg(test)]
mod tests;
