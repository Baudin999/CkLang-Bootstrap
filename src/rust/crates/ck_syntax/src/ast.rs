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

use crate::{SyntaxChild, SyntaxNode};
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
/// name. The four kinds N1 collects — `record`, `data`, `fn`, `const` — each
/// wrap the underlying node so later slices can hang body accessors off them
/// without re-classifying.
#[derive(Debug, Clone, Copy)]
pub enum DeclHead<'a> {
    Record(RecordDecl<'a>),
    Data(DataDecl<'a>),
    Fn(FnDecl<'a>),
    Const(ConstDecl<'a>),
}

impl<'a> DeclHead<'a> {
    /// Classify a top-level node as a declaration head, or `None` for nodes
    /// that are not one of the four N1 declaration kinds (module headers,
    /// trivia, error nodes, and not-yet-projected declaration kinds).
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        match node.kind {
            SyntaxKind::RecordDecl => Some(Self::Record(RecordDecl(node))),
            SyntaxKind::DataDecl => Some(Self::Data(DataDecl(node))),
            SyntaxKind::FnDecl => Some(Self::Fn(FnDecl(node))),
            SyntaxKind::ConstDecl => Some(Self::Const(ConstDecl(node))),
            _ => None,
        }
    }

    /// The declared name token (first direct `Ident`), or `None` if the
    /// declaration is malformed and has no name.
    #[must_use]
    pub fn name(&self) -> Option<NameToken> {
        match self {
            Self::Record(d) => d.name(),
            Self::Data(d) => d.name(),
            Self::Fn(d) => d.name(),
            Self::Const(d) => d.name(),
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

impl<'a> FnDecl<'a> {
    /// The underlying CST node — the body-resolution projection
    /// (`crate::bodies`) reaches the parameter list and block through it.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SyntaxBuilder;
    use ck_lex::Token;
    use ck_span::{BytePos, FileId};

    fn tok(kind: SyntaxKind, start: u32, end: u32) -> Token {
        Token {
            kind,
            span: Span::new(FileId(0), BytePos(start), BytePos(end)),
        }
    }

    /// Build `<decl_kind> <keyword> Name` with the name nested behind a child
    /// node first, to prove `name()` ignores nested idents and picks the
    /// first *direct* `Ident` token. Mirrors the real CST shape for e.g.
    /// `fn id<T>(...)` where `T` is an `Ident` inside a `GenericParams` node.
    fn fn_decl_with_generics() -> SyntaxNode {
        // fn id <T> — id is the direct name, T is nested in GenericParams.
        let mut b = SyntaxBuilder::new(FileId(0));
        b.start_node(SyntaxKind::SourceFile);
        b.start_node(SyntaxKind::FnDecl);
        b.token(tok(SyntaxKind::Fn, 0, 2));
        b.token(tok(SyntaxKind::Ident, 3, 5)); // "id" — the name
        b.start_node(SyntaxKind::GenericParams);
        b.token(tok(SyntaxKind::LAngle, 5, 6));
        b.token(tok(SyntaxKind::Ident, 6, 7)); // "T" — nested, NOT the name
        b.token(tok(SyntaxKind::RAngle, 7, 8));
        b.finish_node();
        b.finish_node();
        b.finish_root()
    }

    fn first_decl(root: &SyntaxNode) -> &SyntaxNode {
        let SyntaxChild::Node(n) = &root.children[0] else {
            panic!("expected a node child");
        };
        n
    }

    #[test]
    fn fn_name_is_first_direct_ident_not_nested_generic() {
        let root = fn_decl_with_generics();
        let decl = DeclHead::from_node(first_decl(&root)).expect("FnDecl");
        let name = decl.name().expect("has a name");
        // The name span is "id" [3..5], not the generic "T" [6..7].
        assert_eq!(name.span, Span::new(FileId(0), BytePos(3), BytePos(5)));
        let src = "fn id<T>";
        assert_eq!(name.text(src), "id");
    }

    #[test]
    fn from_node_classifies_each_decl_kind() {
        for (kind, ctor_kw) in [
            (SyntaxKind::RecordDecl, SyntaxKind::Record),
            (SyntaxKind::DataDecl, SyntaxKind::Data),
            (SyntaxKind::ConstDecl, SyntaxKind::Const),
        ] {
            let mut b = SyntaxBuilder::new(FileId(0));
            b.start_node(SyntaxKind::SourceFile);
            b.start_node(kind);
            b.token(tok(ctor_kw, 0, 1));
            b.token(tok(SyntaxKind::Ident, 2, 5));
            b.finish_node();
            let root = b.finish_root();
            let decl = DeclHead::from_node(first_decl(&root)).expect("a decl head");
            assert!(decl.name().is_some(), "{kind:?} should resolve a name");
        }
    }

    #[test]
    fn non_decl_node_is_not_a_decl_head() {
        let mut b = SyntaxBuilder::new(FileId(0));
        b.start_node(SyntaxKind::SourceFile);
        b.start_node(SyntaxKind::ModuleHeader);
        b.token(tok(SyntaxKind::Mod, 0, 3));
        b.token(tok(SyntaxKind::Ident, 4, 7));
        b.finish_node();
        let root = b.finish_root();
        let header_node = first_decl(&root);
        assert!(DeclHead::from_node(header_node).is_none());
        // ...but it IS a module header, with a readable name.
        let hdr = ModuleHeader::from_node(header_node).expect("ModuleHeader");
        assert_eq!(hdr.name().expect("name").text("mod Foo"), "Foo");
    }

    /// Build `effect Log { fn info(...) fn warn(...) }` with the effect name
    /// as a direct token and two `EffectOp` child nodes, to prove `name()`
    /// reads the effect name and `operations()` yields each op's name.
    fn effect_decl_with_two_ops() -> SyntaxNode {
        let mut b = SyntaxBuilder::new(FileId(0));
        b.start_node(SyntaxKind::SourceFile);
        b.start_node(SyntaxKind::EffectDecl);
        b.token(tok(SyntaxKind::Effect, 0, 6));
        b.token(tok(SyntaxKind::Ident, 7, 10)); // "Log" — the effect name
        b.start_node(SyntaxKind::EffectOp);
        b.token(tok(SyntaxKind::Fn, 13, 15));
        b.token(tok(SyntaxKind::Ident, 16, 20)); // "info"
        b.finish_node();
        b.start_node(SyntaxKind::EffectOp);
        b.token(tok(SyntaxKind::Fn, 21, 23));
        b.token(tok(SyntaxKind::Ident, 24, 28)); // "warn"
        b.finish_node();
        b.finish_node();
        b.finish_root()
    }

    #[test]
    fn effect_decl_reads_name_and_operation_names() {
        let src = "effect Log { fn info fn warn }";
        let root = effect_decl_with_two_ops();
        let node = first_decl(&root);
        let eff = EffectDecl::from_node(node).expect("EffectDecl");
        assert_eq!(eff.name().expect("effect name").text(src), "Log");
        let ops: Vec<&str> = eff
            .operations()
            .map(|op| op.name().expect("op name").text(src))
            .collect();
        assert_eq!(ops, ["info", "warn"], "operations() yields ops in order");
    }

    #[test]
    fn effect_decl_from_non_effect_node_is_none() {
        let root = fn_decl_with_generics();
        assert!(EffectDecl::from_node(first_decl(&root)).is_none());
    }

    #[test]
    fn malformed_decl_without_name_returns_none() {
        // `fn` with no following identifier — the parser's error-recovery
        // shape. name() must be None so the resolver skips it.
        let mut b = SyntaxBuilder::new(FileId(0));
        b.start_node(SyntaxKind::SourceFile);
        b.start_node(SyntaxKind::FnDecl);
        b.token(tok(SyntaxKind::Fn, 0, 2));
        b.start_node(SyntaxKind::Error);
        b.finish_node();
        b.finish_node();
        let root = b.finish_root();
        let decl = DeclHead::from_node(first_decl(&root)).expect("FnDecl");
        assert!(decl.name().is_none());
    }
}
