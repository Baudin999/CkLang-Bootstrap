//! Typed CST projection for **body resolution** (name-resolution slice N3).
//!
//! Where [`crate::ast`] projects declaration *heads*, this module projects the
//! constructs the resolver walks *inside* a body: the binders that introduce
//! names (`let`, parameters, patterns, lambda / `for` / `match` / `trap`
//! binders) and the value-position references that consume them. The name
//! resolver (`ck_resolve`) does not depend on `ck_lex`, so it cannot match a
//! [`SyntaxKind`]; every kind-discrimination therefore lives here, behind
//! [`classify_expr`] / [`classify_pat`] and a set of thin accessor wrappers
//! (`docs/impl/resolution/N3-local-scope-resolution.md`).
//!
//! The projection is deliberately coarse: only the nodes that open a scope,
//! bind a name, or *are* a reference get a dedicated [`Expr`] / [`Pat`]
//! variant. Every other expression form (calls, binary/unary ops, member /
//! index access, `if` / `while`, record / list literals, …) collapses to
//! [`Expr::Other`], and the resolver walks its child nodes generically — a
//! reference can only surface as a [`PathExpr`] leaf, and a binder only inside
//! a pattern position, both of which are projected explicitly.

use crate::ast::{NameToken, first_ident_token};
use crate::loops::ForStmt;
use crate::{SyntaxChild, SyntaxNode};
use ck_lex::SyntaxKind;

/// Direct child *nodes* of `node`, in source order, skipping terminal tokens
/// (trivia, keywords, punctuation). The resolver iterates these to recurse
/// into [`Expr::Other`] subtrees and to walk a [`Block`]'s statements.
pub fn child_nodes(node: &SyntaxNode) -> impl Iterator<Item = &SyntaxNode> {
    node.children.iter().filter_map(|child| match child {
        SyntaxChild::Node(n) => Some(n.as_ref()),
        SyntaxChild::Token(_) => None,
    })
}

/// The first direct child node of `node`, or `None` if it has only tokens.
pub(crate) fn first_node(node: &SyntaxNode) -> Option<&SyntaxNode> {
    child_nodes(node).next()
}

/// The first direct child node of `node` whose kind is `kind`.
pub(crate) fn node_of_kind(node: &SyntaxNode, kind: SyntaxKind) -> Option<&SyntaxNode> {
    child_nodes(node).find(|n| n.kind == kind)
}

/// The first direct child node that appears *after* the first token of kind
/// `tok`. Used to read the right-hand side of `let … = rhs`, a lambda body
/// after `=>`, a `for` iterable after `in`, and so on — positions defined by
/// the separating token rather than by child kind.
pub(crate) fn node_after_token(node: &SyntaxNode, tok: SyntaxKind) -> Option<&SyntaxNode> {
    let mut seen = false;
    for child in &node.children {
        match child {
            SyntaxChild::Token(t) if t.kind == tok => seen = true,
            SyntaxChild::Node(n) if seen => return Some(n.as_ref()),
            _ => {}
        }
    }
    None
}

/// Whether `node` has a direct token child of kind `tok`.
pub(crate) fn has_token(node: &SyntaxNode, tok: SyntaxKind) -> bool {
    node.children
        .iter()
        .any(|c| matches!(c, SyntaxChild::Token(t) if t.kind == tok))
}

// -- Function / const bodies -------------------------------------------------

impl<'a> crate::ast::FnDecl<'a> {
    /// The function's parameters, in order. Empty for `fn f()`.
    pub fn params(&self) -> impl Iterator<Item = Param<'a>> {
        node_of_kind(self.node(), SyntaxKind::ParamList)
            .into_iter()
            .flat_map(child_nodes)
            .filter(|n| n.kind == SyntaxKind::Param)
            .map(Param)
    }

    /// The generic-parameter binders this fn introduces, in declaration order.
    /// `fn map<A, B>(…)` yields `A` then `B`; a non-generic `fn f(…)` yields
    /// none.
    ///
    /// **The same projection every other declaration reads**
    /// ([`crate::generic_params`]): each binder pairs with the `: TypeExpr`
    /// annotation the parser appended beside it, so a bare binder (`T`) is a
    /// type parameter and an annotated one (`n: Size`) is a **value** parameter
    /// — one list, one rule, no arm for the `fn` case. The parser has always
    /// produced the annotation here (`parse_generic_params` is one production
    /// used at every binding site); this accessor used to yield bare
    /// [`NameToken`]s and threw it away, which is how a `fn`'s value binder came
    /// to be silently allocated a type variable.
    #[must_use]
    pub fn generic_params(&self) -> Vec<crate::TypeParam<'a>> {
        crate::generic_params(self.node())
    }

    /// The function's evaluatable body expression: a `{ … }` [`SyntaxKind::Block`]
    /// or, for the general expression body `fn f(...) -> R = expr`, that body
    /// expression ([`Self::expr_body`]). `None` if the declaration is malformed,
    /// bodyless (abstract), or carries an `= intrinsic` body. Both forms are
    /// expression nodes, so the resolver / lowerer / type-checker (which lower
    /// and check the body root against `R`) consume them through one accessor.
    #[must_use]
    pub fn body(&self) -> Option<&'a SyntaxNode> {
        node_of_kind(self.node(), SyntaxKind::Block).or_else(|| self.expr_body())
    }

    /// The inner expression of a general `= expr` body ([`SyntaxKind::ExprBody`]),
    /// or `None` for a block / intrinsic / bodyless `fn`. The `ExprBody` node
    /// wraps the `=` token plus the body expression, so its first child *node*
    /// is that expression.
    #[must_use]
    pub fn expr_body(&self) -> Option<&'a SyntaxNode> {
        first_node(node_of_kind(self.node(), SyntaxKind::ExprBody)?)
    }

    /// The declared return type — the [`TypeRef`] after `->`. `None` if the
    /// declaration omits the `-> Ret` clause; TY2 reads `Unit` in that
    /// position (`docs/impl/type-system/TY2-synthesis-core.md`).
    #[must_use]
    pub fn return_type(&self) -> Option<TypeRef<'a>> {
        let ret = node_of_kind(self.node(), SyntaxKind::ReturnType)?;
        type_ref_child(ret)
    }

    /// The signature's *structural shape*: the significant-token text of every
    /// signature element — generics, parameter list, return type, effect clause
    /// — trivia collapsed to one space, the body block omitted. Header/impl
    /// matching (slice N5) compares a header `fn`'s shape against its impl's; an
    /// inequality is **E0403** (`docs/impl/resolution/N5-header-impl-matching.md`).
    /// The comparison is deliberately syntactic (`Int` vs `Float`, not resolved
    /// types), so it stays a name-resolution check; excluding the body is the
    /// only filter needed, since the `fn` keyword and name are token children.
    #[must_use]
    pub fn signature_shape(&self, src: &str) -> String {
        let mut tokens: Vec<&str> = Vec::new();
        for child in &self.node().children {
            // Exclude every body shape so a header's bodyless `fn` matches its impl.
            if let SyntaxChild::Node(n) = child
                && n.kind != SyntaxKind::Block
                && n.kind != SyntaxKind::IntrinsicBody
                && n.kind != SyntaxKind::ExprBody
            {
                collect_significant_tokens(n, src, &mut tokens);
            }
        }
        tokens.join(" ")
    }
}

/// Append the text of every non-trivia token in `node`'s subtree to `out`, in
/// source order. Used to render a signature's [structural shape](crate::FnDecl::signature_shape).
fn collect_significant_tokens<'a>(node: &SyntaxNode, src: &'a str, out: &mut Vec<&'a str>) {
    for child in &node.children {
        match child {
            SyntaxChild::Token(t) if !is_trivia(t.kind) => {
                out.push(&src[t.span.start.to_usize()..t.span.end.to_usize()]);
            }
            SyntaxChild::Node(n) => collect_significant_tokens(n, src, out),
            SyntaxChild::Token(_) => {}
        }
    }
}

/// Whether `kind` is a trivia token (whitespace, newline, or any comment) —
/// content that carries no signature meaning and is skipped when comparing
/// header/impl signature shapes.
pub(crate) const fn is_trivia(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::Whitespace
            | SyntaxKind::Newline
            | SyntaxKind::LineComment
            | SyntaxKind::BlockComment
            | SyntaxKind::DocComment
            | SyntaxKind::ProseBlock
    )
}

impl<'a> crate::ast::ConstDecl<'a> {
    /// The constant's initializer expression (the node after `=`), or `None`
    /// if the declaration is malformed.
    #[must_use]
    pub fn value(&self) -> Option<&'a SyntaxNode> {
        node_after_token(self.node(), SyntaxKind::Eq)
    }

    /// The declared type ascription (the type node after `:`), or `None` if
    /// the declaration is malformed. Mirrors [`Param::ty`].
    #[must_use]
    pub fn ty(&self) -> Option<TypeRef<'a>> {
        type_ref_child(self.node())
    }
}

impl<'a> crate::ast::ActorMethodSlot<'a> {
    /// The slot's typed parameters, in source order. Empty for `spawn()` /
    /// `despawn()` (and any `http(…)` slot the resolver lowers). Mirrors
    /// [`crate::ast::FnDecl::params`] — the three function-shaped actor slots
    /// share the same `ParamList` shape (`docs/impl/resolution/N8-actor-decl.md`).
    pub fn params(&self) -> impl Iterator<Item = Param<'a>> {
        node_of_kind(self.node(), SyntaxKind::ParamList)
            .into_iter()
            .flat_map(child_nodes)
            .filter(|n| n.kind == SyntaxKind::Param)
            .map(Param)
    }
}

/// One `name: TypeExpr` parameter slot. A parameter binds `name` into the
/// function's outermost (parameter) scope frame.
#[derive(Debug, Clone, Copy)]
pub struct Param<'a>(&'a SyntaxNode);

impl<'a> Param<'a> {
    /// The bound parameter name (first `Ident` token), or `None` if malformed.
    #[must_use]
    pub fn name(&self) -> Option<NameToken> {
        first_ident_token(self.0)
    }

    /// The parameter's type annotation — the [`TypeRef`] after the mandatory
    /// `:`. `None` only on a malformed parameter (the parser already
    /// diagnosed). Type-stage slice TY2 consumes this; see
    /// `docs/impl/type-system/TY2-synthesis-core.md`.
    #[must_use]
    pub fn ty(&self) -> Option<TypeRef<'a>> {
        type_ref_child(self.0)
    }
}

// -- Expression-side classification ------------------------------------------

/// What an expression-position node is, from the resolver's point of view.
/// Only scope-opening, binding, and reference nodes are distinguished; every
/// other form is [`Expr::Other`] and is walked generically via
/// [`child_nodes`].
#[derive(Debug, Clone, Copy)]
pub enum Expr<'a> {
    /// A value-position path — a reference to resolve (if single-segment) or
    /// defer to qualified-path resolution (if it spans `::`).
    Reference(PathExpr<'a>),
    /// A `{ … }` block: opens a new block scope.
    Block(Block<'a>),
    /// A `(params) => body` lambda: its parameters open a new scope.
    Lambda(LambdaExpr<'a>),
    /// A `match scrutinee { arms }`: each arm's pattern opens a scope.
    Match(MatchExpr<'a>),
    /// A `for pat in iter { … }`: the binder pattern opens a scope.
    For(ForStmt<'a>),
    /// A `trap (pat) { … }`: the binder pattern opens a scope.
    Trap(TrapStmt<'a>),
    /// A `let pat = value;` binding statement.
    Let(LetStmt<'a>),
    /// Any other node — recurse into its child nodes.
    Other(&'a SyntaxNode),
}

/// Classify an expression / statement-position `node` for the resolver.
#[must_use]
pub fn classify_expr(node: &SyntaxNode) -> Expr<'_> {
    match node.kind {
        SyntaxKind::PathExpr => Expr::Reference(PathExpr(node)),
        SyntaxKind::Block => Expr::Block(Block(node)),
        SyntaxKind::LambdaExpr => Expr::Lambda(LambdaExpr(node)),
        SyntaxKind::MatchExpr => Expr::Match(MatchExpr(node)),
        SyntaxKind::ForStmt => Expr::For(ForStmt(node)),
        SyntaxKind::TrapStmt => Expr::Trap(TrapStmt(node)),
        SyntaxKind::LetStmt => Expr::Let(LetStmt(node)),
        _ => Expr::Other(node),
    }
}

/// A value-position path expression. A single-segment path (`x`, `f`) is a
/// name reference the resolver resolves now; a multi-segment path
/// (`Mod::g`, `Effect::op`) is deferred to qualified-path resolution (N4).
#[derive(Debug, Clone, Copy)]
pub struct PathExpr<'a>(&'a SyntaxNode);

impl<'a> PathExpr<'a> {
    /// View `node` as a path expression, or `None` if it is a different kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::PathExpr).then_some(Self(node))
    }

    /// The head identifier token (first `Ident`), or `None` if malformed.
    #[must_use]
    pub fn head(&self) -> Option<NameToken> {
        first_ident_token(self.0)
    }

    /// Whether the path spans more than one segment (`a::b`). Such paths are
    /// resolved by the qualified-path pass (N4), not by local resolution.
    #[must_use]
    pub fn is_qualified(&self) -> bool {
        has_token(self.0, SyntaxKind::Colon2)
    }

    /// Every segment name token, in source order: the head plus each segment
    /// after a `::` (`Net::Tcp::Socket` → `Net`, `Tcp`, `Socket`). The
    /// qualified-path pass (N4) walks these to anchor the head and narrow each
    /// subsequent segment.
    ///
    /// A segment's turbofish (`List::<Int>::new`) lives in a nested
    /// [`SyntaxKind::Turbofish`] node, so its type arguments are *not* direct
    /// `Ident` token children and never appear here — `segments()` yields the
    /// path's own segments only, never the types it is parameterised by.
    pub fn segments(&self) -> impl Iterator<Item = NameToken> + '_ {
        self.0.children.iter().filter_map(|child| match child {
            // `Ident`, plus the `receive` keyword when it is a terminal slot
            // segment (`Actor::Actor::receive`) — a receive slot keeps its
            // keyword token yet is named like any slot (owner, 2026-07-22).
            SyntaxChild::Token(t)
                if t.kind == SyntaxKind::Ident || t.kind == SyntaxKind::Receive =>
            {
                Some(NameToken { span: t.span })
            }
            _ => None,
        })
    }
}

/// A `{ … }` block. The resolver opens a scope frame for it and walks its
/// statements in order; bindings accumulate into that one frame.
#[derive(Debug, Clone, Copy)]
pub struct Block<'a>(&'a SyntaxNode);

impl<'a> Block<'a> {
    /// View `node` as a block, or `None` if it is a different kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::Block).then_some(Self(node))
    }

    /// The block's statement / trailing-expression child nodes, in order.
    pub fn items(&self) -> impl Iterator<Item = &'a SyntaxNode> {
        child_nodes(self.0)
    }
}

/// A literal expression (`Literal`) wrapping one literal token (`IntLit`,
/// `StringLit`, `TrueKw`, …).
#[derive(Debug, Clone, Copy)]
pub struct LiteralExpr<'a>(&'a SyntaxNode);

impl<'a> LiteralExpr<'a> {
    /// View `node` as a literal, or `None` if it is a different kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::Literal).then_some(Self(node))
    }

    /// The literal token's kind (`IntLit`, `FloatLit`, `StringLit`, `CharLit`,
    /// `TrueKw`, `FalseKw`) — the first non-trivia token child.
    #[must_use]
    pub fn token_kind(&self) -> Option<SyntaxKind> {
        self.0.children.iter().find_map(|c| match c {
            SyntaxChild::Token(t) if !is_trivia(t.kind) => Some(t.kind),
            _ => None,
        })
    }

    /// The optional `Turbofish` child carried by numeric literals
    /// (`8::<i32>`, `3.14::<f64>`) — the universal-pin syntax at the literal
    /// site (`docs/impl/type-system/inference.md#turbofish-the-universal-explicit-pin`).
    /// `None` for a non-numeric literal or a numeric literal with no
    /// explicit type ascription.
    #[must_use]
    pub fn turbofish(self) -> Option<&'a SyntaxNode> {
        self.0.children.iter().find_map(|c| match c {
            SyntaxChild::Node(n) if n.kind == SyntaxKind::Turbofish => Some(n.as_ref()),
            _ => None,
        })
    }

    /// The underlying CST node — needed by the type stage to read the
    /// literal's source text and any [`turbofish`](Self::turbofish) child.
    #[must_use]
    pub const fn node(self) -> &'a SyntaxNode {
        self.0
    }
}

/// A call expression (`CallExpr`): a callee followed by an [`ArgList`].
#[derive(Debug, Clone, Copy)]
pub struct CallExpr<'a>(&'a SyntaxNode);

impl<'a> CallExpr<'a> {
    /// View `node` as a call, or `None` if it is a different kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::CallExpr).then_some(Self(node))
    }

    /// The callee expression — the first child node that is not the argument
    /// list (the `CallExpr` shape is `Callee ArgList`).
    #[must_use]
    pub fn callee(&self) -> Option<&'a SyntaxNode> {
        child_nodes(self.0).find(|n| n.kind != SyntaxKind::ArgList)
    }

    /// The argument expressions, in order (the child nodes of the `ArgList`).
    pub fn args(&self) -> impl Iterator<Item = &'a SyntaxNode> {
        node_of_kind(self.0, SyntaxKind::ArgList)
            .into_iter()
            .flat_map(child_nodes)
    }
}

/// A parenthesized expression (`ParenExpr`): `( Expr )`, a pure grouping node
/// that lowering unwraps.
#[derive(Debug, Clone, Copy)]
pub struct ParenExpr<'a>(&'a SyntaxNode);

impl<'a> ParenExpr<'a> {
    /// View `node` as a parenthesized expression, or `None` otherwise.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::ParenExpr).then_some(Self(node))
    }

    /// The inner expression the parentheses group.
    #[must_use]
    pub fn inner(&self) -> Option<&'a SyntaxNode> {
        first_node(self.0)
    }
}

/// A list literal (`ListExpr`): `[ Expr (, Expr)* ,? ] Turbofish?`. The
/// optional [`turbofish`](Self::turbofish) carries the element-type / size
/// pin (`[1, 2, 3]::<Int, 12>`, `[]::<Int, 12>`); a bare literal synthesizes
/// its element type from its contents and its size bound from its length.
#[derive(Debug, Clone, Copy)]
pub struct ListExpr<'a>(&'a SyntaxNode);

impl<'a> ListExpr<'a> {
    /// View `node` as a list literal, or `None` if it is a different kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::ListExpr).then_some(Self(node))
    }

    /// The element expressions, in order. Neither trailing pin child is an
    /// element, so both are filtered (`plan_values_02.md` §1b): the `Turbofish`
    /// specialization (`[1,2,3]::<Int,12>`) and the `CoercionTarget` letter
    /// re-bound (`[1,2,3]::List<Int,12>`) — counting a coercion target as an
    /// element would inflate the §1.4 measure by one and mis-gate the fit check.
    pub fn elements(&self) -> impl Iterator<Item = &'a SyntaxNode> {
        child_nodes(self.0)
            .filter(|n| !matches!(n.kind, SyntaxKind::Turbofish | SyntaxKind::CoercionTarget))
    }

    /// The optional `Turbofish` child (`::<Int, 12>`) — the universal-pin
    /// syntax at the list-literal site. `None` for a bare literal.
    #[must_use]
    pub fn turbofish(self) -> Option<&'a SyntaxNode> {
        self.0.children.iter().find_map(|c| match c {
            SyntaxChild::Node(n) if n.kind == SyntaxKind::Turbofish => Some(n.as_ref()),
            _ => None,
        })
    }
}

/// A postfix coercion (`CoercionExpr`): a coerced value + a trailing
/// [`SyntaxKind::CoercionTarget`] — the §1b `<value>::Type` surface (`(a+b)::T`).
#[derive(Debug, Clone, Copy)]
pub struct CoercionExpr<'a>(&'a SyntaxNode);

impl<'a> CoercionExpr<'a> {
    /// View `node` as a postfix coercion, or `None` for a different kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::CoercionExpr).then_some(Self(node))
    }
    /// The coerced value — the first child that is not the `CoercionTarget`.
    #[must_use]
    pub fn value(self) -> Option<&'a SyntaxNode> {
        child_nodes(self.0).find(|n| n.kind != SyntaxKind::CoercionTarget)
    }
}

/// A record-construction literal (`RecordExpr`): an optional head [`PathExpr`]
/// followed by a [`SyntaxKind::RecordExprFieldList`]. Three surface shapes share
/// the node: the named literal `R { f: v, … }` (head present), the
/// projection-target shell `Q {}` (head present, empty field list), and the
/// anonymous brace `{ f: v }` on the right of a `with` (no head). The optional
/// `::<…>` turbofish (the type-pinned `{}::<Admin>` projection target) lives in
/// a trailing [`SyntaxKind::Turbofish`] child, like the list / literal sites.
#[derive(Debug, Clone, Copy)]
pub struct RecordExpr<'a>(&'a SyntaxNode);

impl<'a> RecordExpr<'a> {
    /// View `node` as a record literal, or `None` if it is a different kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::RecordExpr).then_some(Self(node))
    }

    /// The head type path (`R` in `R { … }`), or `None` for the anonymous
    /// brace form (`{ f: v }` on the right of a `with`). The head is the first
    /// child node that is a [`PathExpr`]; the field list and any turbofish are
    /// the other children.
    #[must_use]
    pub fn head(&self) -> Option<&'a SyntaxNode> {
        child_nodes(self.0).find(|n| n.kind == SyntaxKind::PathExpr)
    }

    /// The field initializers, in source order (the children of the
    /// [`SyntaxKind::RecordExprFieldList`]). Empty for `R {}` / `Q {}`.
    pub fn fields(&self) -> impl Iterator<Item = RecordExprField<'a>> {
        node_of_kind(self.0, SyntaxKind::RecordExprFieldList)
            .into_iter()
            .flat_map(child_nodes)
            .filter_map(RecordExprField::from_node)
    }
}

/// One `name: value` slot inside a [`RecordExpr`]'s field list
/// (`RecordExprField`). Pun shorthand is not in the grammar (slice 19), so every
/// field is `Ident : Expr` — the name token then the value expression.
#[derive(Debug, Clone, Copy)]
pub struct RecordExprField<'a>(&'a SyntaxNode);

impl<'a> RecordExprField<'a> {
    /// View `node` as a record-literal field, or `None` for a different kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::RecordExprField).then_some(Self(node))
    }

    /// The field's name token (the leading `Ident`), or `None` if malformed.
    #[must_use]
    pub fn name(&self) -> Option<NameToken> {
        first_ident_token(self.0)
    }

    /// The field's value expression (the node after `:`), or `None` for a
    /// parser-recovered field missing its value.
    #[must_use]
    pub fn value(&self) -> Option<&'a SyntaxNode> {
        first_node(self.0)
    }
}

/// A value-position type test (`TypeTestExpr`): `value is Type` /
/// `value is not Type`. `TY7` reads the type + negation for narrowing.
#[derive(Debug, Clone, Copy)]
pub struct TypeTestExpr<'a>(&'a SyntaxNode);

impl<'a> TypeTestExpr<'a> {
    /// View `node` as a type test, or `None` for a different kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::TypeTestExpr).then_some(Self(node))
    }

    /// The tested value — the first child node that is not the type operand.
    #[must_use]
    pub fn value(&self) -> Option<&'a SyntaxNode> {
        child_nodes(self.0).find(|n| TypeRef::from_node(n).is_none())
    }

    /// The asserted type — the [`TypeRef`] child after `is` (`is not`).
    #[must_use]
    pub fn ty(&self) -> Option<TypeRef<'a>> {
        child_nodes(self.0).find_map(TypeRef::from_node)
    }

    /// `true` for the `is not` form (a `Not` token follows the `Is`).
    #[must_use]
    pub fn is_negated(&self) -> bool {
        has_token(self.0, SyntaxKind::Not)
    }
}

/// A `(params) => body` lambda literal.
#[derive(Debug, Clone, Copy)]
pub struct LambdaExpr<'a>(&'a SyntaxNode);

impl<'a> LambdaExpr<'a> {
    /// View `node` as a lambda, or `None` if it is a different kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::LambdaExpr).then_some(Self(node))
    }

    /// The lambda's parameters, in order.
    pub fn params(&self) -> impl Iterator<Item = LambdaParam<'a>> {
        node_of_kind(self.0, SyntaxKind::LambdaParamList)
            .into_iter()
            .flat_map(child_nodes)
            .filter(|n| n.kind == SyntaxKind::LambdaParam)
            .map(LambdaParam)
    }

    /// The lambda body expression (the node after `=>`).
    #[must_use]
    pub fn body(&self) -> Option<&'a SyntaxNode> {
        node_after_token(self.0, SyntaxKind::FatArrow)
    }
}

/// One lambda parameter — a binder and its mandatory annotation, `x: Int`.
#[derive(Debug, Clone, Copy)]
pub struct LambdaParam<'a>(&'a SyntaxNode);

impl<'a> LambdaParam<'a> {
    /// The bound parameter name, or `None` if malformed.
    #[must_use]
    pub fn name(&self) -> Option<NameToken> {
        first_ident_token(self.0)
    }

    /// The parameter's type annotation, the [`TypeRef`] after `:`. `None` only
    /// when it is missing, which the parser already reported (E0112).
    #[must_use]
    pub fn ty(&self) -> Option<TypeRef<'a>> {
        type_ref_child(self.0)
    }

    /// View `node` as a lambda parameter, or `None` if it is a different kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::LambdaParam).then_some(Self(node))
    }

    /// The parameter node's span, the key its annotation is found by.
    #[must_use]
    pub const fn span(&self) -> ck_span::Span {
        self.0.span
    }
}

/// A `match scrutinee { arm* }` expression.
#[derive(Debug, Clone, Copy)]
pub struct MatchExpr<'a>(&'a SyntaxNode);

impl<'a> MatchExpr<'a> {
    /// The scrutinee expression (resolved in the enclosing scope).
    #[must_use]
    pub fn scrutinee(&self) -> Option<&'a SyntaxNode> {
        first_node(self.0)
    }

    /// The match arms, in order.
    pub fn arms(&self) -> impl Iterator<Item = MatchArm<'a>> {
        child_nodes(self.0)
            .filter(|n| n.kind == SyntaxKind::MatchArm)
            .map(MatchArm)
    }
}

/// One `pattern when guard? -> body` arm. The arm's pattern opens a scope that
/// covers the guard and the body.
#[derive(Debug, Clone, Copy)]
pub struct MatchArm<'a>(&'a SyntaxNode);

impl<'a> MatchArm<'a> {
    /// The arm's binder pattern (the first child node).
    #[must_use]
    pub fn pattern(&self) -> Option<&'a SyntaxNode> {
        first_node(self.0)
    }

    /// The arm's `when` guard expression, if present.
    #[must_use]
    pub fn guard(&self) -> Option<&'a SyntaxNode> {
        node_of_kind(self.0, SyntaxKind::WhenGuard).and_then(first_node)
    }

    /// The arm body expression (the node after `->`).
    #[must_use]
    pub fn body(&self) -> Option<&'a SyntaxNode> {
        node_after_token(self.0, SyntaxKind::Arrow)
    }
}

/// A `trap (pat) { body }` handler statement.
#[derive(Debug, Clone, Copy)]
pub struct TrapStmt<'a>(&'a SyntaxNode);

impl<'a> TrapStmt<'a> {
    /// View `node` as a `trap` statement, or `None` if it is a different kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::TrapStmt).then_some(Self(node))
    }

    /// The handler's binder pattern (the first child node).
    #[must_use]
    pub fn pattern(&self) -> Option<&'a SyntaxNode> {
        first_node(self.0)
    }

    /// The handler body block.
    #[must_use]
    pub fn body(&self) -> Option<&'a SyntaxNode> {
        node_of_kind(self.0, SyntaxKind::Block)
    }
}

/// A `let pat = value;` binding statement.
#[derive(Debug, Clone, Copy)]
pub struct LetStmt<'a>(&'a SyntaxNode);

impl<'a> LetStmt<'a> {
    /// View `node` as a `let` statement, or `None` if it is a different kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::LetStmt).then_some(Self(node))
    }

    /// The bound pattern (the first child node).
    #[must_use]
    pub fn pattern(&self) -> Option<&'a SyntaxNode> {
        first_node(self.0)
    }

    /// Whether the binding is declared **mutable** — a `let mut x = e`. The
    /// `mut` keyword sits between `let` and the pattern (the parser keeps its
    /// token inside the `LetStmt` node); its presence declares a `uniq` local,
    /// the one legal target of a `with mut` rebind (`docs/syntax.md` ·
    /// "Mutation: `with` and `with mut`"). A plain `let` is immutable.
    #[must_use]
    pub fn is_mut(&self) -> bool {
        has_token(self.0, SyntaxKind::Mut)
    }

    /// The initializer expression (the node after `=`). Resolved in the scope
    /// *before* the pattern's binders are introduced.
    #[must_use]
    pub fn value(&self) -> Option<&'a SyntaxNode> {
        node_after_token(self.0, SyntaxKind::Eq)
    }

    /// The optional `: T` annotation — present when the binder is wrapped in a
    /// [`SyntaxKind::TypeAssertPattern`] (`let x: Int = e`), absent when the
    /// pattern is a bare identifier (`let x = e`). TY2 reads this to decide
    /// whether the initializer types in synth or check mode.
    #[must_use]
    pub fn ty(&self) -> Option<TypeRef<'a>> {
        let pat = self.pattern()?;
        if pat.kind != SyntaxKind::TypeAssertPattern {
            return None;
        }
        type_ref_child(pat)
    }
}

/// A type-position reference — either a single [`SyntaxKind::TypeExpr`] (the
/// common case: `Int`, `List<Cat>`) or a [`SyntaxKind::UnionType`] of two or
/// more `TypeExpr` members (`Task or TaskErr`). The slim wrapper keeps the
/// shape uniform across the three accessors that read a type-position node
/// — [`Param::ty`], [`crate::ast::FnDecl::return_type`], [`LetStmt::ty`] — and
/// is the input the type-stage lift (`ck_types`) walks.
#[derive(Debug, Clone, Copy)]
pub struct TypeRef<'a>(&'a SyntaxNode);

impl<'a> TypeRef<'a> {
    /// View `node` as a type-position reference. Returns `Some` for a
    /// single-type [`SyntaxKind::TypeExpr`], a [`SyntaxKind::UnionType`], a
    /// structural [`SyntaxKind::TupleType`] (`(| T, U |)`), or a
    /// [`SyntaxKind::FnType`] (`Fn(T, U) -> R`).
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        matches!(
            node.kind,
            SyntaxKind::TypeExpr
                | SyntaxKind::UnionType
                | SyntaxKind::TupleType
                | SyntaxKind::FnType
        )
        .then_some(Self(node))
    }

    /// The underlying CST node — the type lift consults `node.kind` to choose
    /// between the single-type and union shapes, and walks its children.
    #[must_use]
    pub const fn node(self) -> &'a SyntaxNode {
        self.0
    }

    /// `true` if this reference wraps a union of two or more members.
    #[must_use]
    pub fn is_union(self) -> bool {
        self.0.kind == SyntaxKind::UnionType
    }

    /// Iterate the union's members for a [`SyntaxKind::UnionType`] node, or
    /// yield the single member for a [`SyntaxKind::TypeExpr`] node. The
    /// resulting `TypeRef`s are always single-type (`is_union()` is `false`),
    /// because [`Self::from_node`]'s `TypeExpr`/`UnionType` discriminant only
    /// folds **one** level — a union's members are bare `TypeExpr`s by parser
    /// construction (`docs/impl/03-parser.md#type-expressions`).
    pub fn members(self) -> impl Iterator<Item = TypeRef<'a>> + 'a {
        TypeRefMembers {
            outer: self.0,
            single_yielded: false,
            child_idx: 0,
        }
    }
}

/// Iterator over a [`TypeRef`]'s member `TypeExpr` children — yields the wrapped
/// node itself for a single type and each `TypeExpr` child for a union.
struct TypeRefMembers<'a> {
    outer: &'a SyntaxNode,
    /// For a single-type outer: whether the lone member has already been yielded.
    single_yielded: bool,
    /// For a union outer: cursor into the union's children.
    child_idx: usize,
}

impl<'a> Iterator for TypeRefMembers<'a> {
    type Item = TypeRef<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.outer.kind == SyntaxKind::UnionType {
            while self.child_idx < self.outer.children.len() {
                let idx = self.child_idx;
                self.child_idx += 1;
                if let SyntaxChild::Node(n) = &self.outer.children[idx]
                    && n.kind == SyntaxKind::TypeExpr
                {
                    return Some(TypeRef(n.as_ref()));
                }
            }
            None
        } else if self.single_yielded {
            None
        } else {
            self.single_yielded = true;
            Some(TypeRef(self.outer))
        }
    }
}

/// Find the first direct child node that is a [`SyntaxKind::TypeExpr`] or a
/// [`SyntaxKind::UnionType`]. The three accessors above share this lookup —
/// the parser wraps every type position in one of those two nodes.
fn type_ref_child(node: &SyntaxNode) -> Option<TypeRef<'_>> {
    child_nodes(node).find_map(TypeRef::from_node)
}
