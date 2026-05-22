//! `SyntaxKind` enum and the [`Token`] struct that ties a kind to a
//! source span. Lives in its own module so the lexer's `lib.rs` stays
//! under the per-file line-count cap (architectural rule R3); the enum
//! itself is the contract shared between lexer and parser and changes
//! with every new production, so it benefits from a focused home.

use ck_span::Span;

/// Every distinguishable token *and* CST node kind in the language. One
/// enum, one kind per distinguishable thing — terminal tokens emitted by
/// the lexer (`Ident`, `Plus`, ...) and non-terminal node kinds emitted
/// by the parser (`SourceFile`, `ModuleHeader`, ...) share the same
/// namespace, mirroring rust-analyzer's `SyntaxKind`. The `SyntaxChild`
/// wrapper in `ck_syntax` disambiguates token vs node when traversing
/// the CST. Identifier text and literal values are not stored on tokens;
/// consumers re-slice the source via the token's `span`.
///
/// Variants that slice 1 does not yet emit are still listed: keeping them
/// in the enum from day 1 is cheaper than adding them later and lets the
/// parser reference them without a placeholder layer. Slice 2 added
/// keyword / literal / trivia recognition; slice 3 adds the first parser
/// node kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SyntaxKind {
    // -- Path / access punctuation --
    /// `::`
    Colon2,
    /// `.`
    Dot,
    /// `<`
    LAngle,
    /// `>`
    RAngle,
    /// `[`
    LBracket,
    /// `]`
    RBracket,

    // -- Delimiters --
    LParen,
    RParen,
    LBrace,
    RBrace,

    // -- Separators --
    Comma,
    Semicolon,
    /// `:`
    Colon,

    // -- Operators --
    Eq,
    EqEq,
    BangEq,
    LAngleEq,
    RAngleEq,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    /// `->`
    Arrow,
    /// `=>`
    FatArrow,
    /// `..`
    DotDot,

    // -- Boolean keywords (recognized in slice 2+) --
    And,
    Or,
    Not,
    Is,
    IsNot,

    // -- Reserved keywords (recognized in slice 2+) --
    Actor,
    Assert,
    Catch,
    Const,
    Data,
    Defer,
    Effect,
    Fn,
    Impl,
    Let,
    Match,
    Mod,
    Provides,
    Record,
    Return,
    Spawn,
    State,
    Test,
    Trait,
    Traits,
    Uses,
    Where,
    When,
    With,

    // -- Identifiers --
    Ident,

    // -- Literals --
    IntLit,
    FloatLit,
    StringLit,
    CharLit,
    TrueKw,
    FalseKw,

    // -- Wildcard --
    /// `_`
    Underscore,

    // -- Trivia --
    Whitespace,
    Newline,
    LineComment,
    BlockComment,
    DocComment,

    // -- Parser node kinds (never emitted by the lexer) --
    /// Root node of a parsed `.ck` (or `.ckh`) file. Always present even
    /// for an empty file: an empty `SourceFile` containing only trivia
    /// and Eof is the well-formed empty-program tree.
    SourceFile,
    /// `mod Name` header line — the first non-trivia construct in every
    /// CkLang file ([modules.md](../../../../docs/modules.md)).
    ModuleHeader,
    /// `record Name <Generics>? <Traits>? { Field* }` declaration
    /// ([records.md](../../../../docs/records.md)). Slice 5.
    RecordDecl,
    /// One `name: TypeExpr` slot inside a `RecordDecl` body. Defaults
    /// (`= expr`) are not parsed in slice 5 — they arrive with the
    /// expression parser. Also used for the named-field variant shape
    /// inside [`VariantNamed`], so a data variant's fields and a record's
    /// fields share the same AST projection.
    RecordField,
    /// `data Name <Generics>? { Variant (, Variant)* ,? }` declaration
    /// ([types.md](../../../../docs/types.md)). Slice 6.
    DataDecl,
    /// One variant inside a [`DataDecl`] body. Children: the variant
    /// name (`Ident`) plus optionally a [`VariantPositional`] or
    /// [`VariantNamed`] payload. A bare variant has only the name.
    DataVariant,
    /// `( TypeExpr (, TypeExpr)* ,? )` payload on a positional data
    /// variant (`Some(T)`, `Invalid(List<Tuple<String, String>>)`).
    VariantPositional,
    /// `{ RecordField (, RecordField)* ,? }` payload on a named-field
    /// data variant (`Auth { reason: String, attempts: u32 }`). Fields
    /// reuse [`RecordField`] so consumers walk records and named-variant
    /// payloads with one code path.
    VariantNamed,
    /// Optional `< Ident (, Ident)* >` binder list immediately after a
    /// declaration's name (`record Pair<A, B>`, `fn split<T>`). The
    /// inner segments are bare `Ident` tokens; no constraints in slice 5.
    GenericParams,
    /// Optional `< TypeExpr (, TypeExpr)* >` argument list at a type
    /// reference (`List<T>`, `Map<String, Int>`).
    GenericArgs,
    /// `traits Ident (, Ident)*` clause on a record declaration
    /// ([records.md#trait-participation](../../../../docs/records.md)).
    TraitsClause,
    /// Any type reference position. Wraps a [`TypePath`] plus an
    /// optional [`GenericArgs`]. Wrapping every type in `TypeExpr`
    /// keeps the AST projection uniform across field/return/param
    /// positions.
    TypeExpr,
    /// `Ident (:: Ident)*` — the path-into-types operator from
    /// [syntax.md](../../../../docs/syntax.md#the-orthogonal-four-symbol-rule).
    /// Always present inside a `TypeExpr`, even for a single segment, so
    /// the AST has one accessor for the head identifier.
    TypePath,
    /// `fn Name <Generics>? ( Params ) ReturnType? EffectClause? Block`
    /// top-level declaration ([syntax.md#function-declaration-rules](../../../../docs/syntax.md#function-declaration-rules)).
    /// Slice 7. The body is parsed as a [`Block`] placeholder until the
    /// expression slice lands; see `docs/impl/03-parser.md`.
    FnDecl,
    /// `( Param (, Param)* ,? )` parameter list inside a [`FnDecl`].
    /// The parens are children of this node so the AST projection's
    /// `params()` accessor has one span to point at.
    ParamList,
    /// One `name: TypeExpr` slot inside a [`ParamList`]. Default values
    /// (`= expr`) are not allowed by the no-default-params rule from
    /// [syntax.md#function-declaration-rules](../../../../docs/syntax.md#function-declaration-rules).
    Param,
    /// `-> TypeExpr` return-type clause on a [`FnDecl`]. Wrapping the
    /// arrow + type in its own node keeps the AST's `return_type()`
    /// accessor a one-liner.
    ReturnType,
    /// `effect Ident (, Ident)*` clause declaring the effects a
    /// [`FnDecl`] requires ([effects.md#using-effects](../../../../docs/effects.md)).
    /// Slice 7 captures the names only; effect-row enforcement lives
    /// in the resolver / type-checker.
    EffectClause,
    /// `{ Expr? }` block body of a [`FnDecl`] / impl method / nested
    /// expression. Slice 7 placed the brace-balanced token bag; slice
    /// 11 replaced that with structured `{ Expr? }` parsing and made
    /// `Block` a primary expression so nested blocks (`{ { 1 } }`)
    /// share one CST shape with fn bodies. Statements (`let`, `defer`,
    /// `return`, `assert`) fill the empty `Stmt*` slot in slice 12 per
    /// the dependency cascade in
    /// [docs/impl/03-parser.md](../../../../docs/impl/03-parser.md).
    Block,
    /// `trait Name <Generics>? { TraitMethod* }` top-level declaration
    /// ([traits.md](../../../../docs/traits.md)). Slice 8. Trait type
    /// parameters use ordinary generic names (no privileged `Self`,
    /// locked 2026-05-21 per `todo.md`).
    TraitDecl,
    /// One method-signature slot inside a [`TraitDecl`] body. Shape is
    /// `fn Name <Generics>? ( Params ) ReturnType? EffectClause?` — a
    /// [`FnDecl`] minus the body. Captured as a distinct node (rather
    /// than reusing [`FnDecl`]) because the trait-body slot rejects a
    /// `Block`, and the AST projection wants `body()` to be absent by
    /// construction rather than absent-by-error.
    TraitMethod,
    /// `impl TypePath <TypeArgs> { FnDecl* }` top-level declaration
    /// ([traits.md#implementation](../../../../docs/traits.md#implementation)).
    /// Slice 9. Every impl uses the unified `<TypeArgs>` form (todo #4
    /// locked 2026-05-21); there is no `on` form and no privileged
    /// `self`. Impl-body methods reuse [`FnDecl`] verbatim — an impl
    /// method is a full function with a body, structurally identical
    /// to a free function. The resolver distinguishes the two by
    /// walking up to the enclosing node.
    ImplDecl,
    /// One literal in expression position: `IntLit`, `FloatLit`,
    /// `StringLit`, `CharLit`, `TrueKw`, or `FalseKw`. Wrapping every
    /// literal in one node kind lets the AST projection expose a single
    /// `Literal` accessor regardless of the underlying token kind, and
    /// keeps the Pratt loop free of token-kind branching at the
    /// primary level. Slice 10.
    Literal,
    /// `Ident (:: Ident)*` in value position. Mirrors [`TypePath`]
    /// exactly: a single-segment bare identifier and a multi-segment
    /// path share one node kind and one AST accessor so consumers walk
    /// both with the same code path. Slice 10. Turbofish (`::<T>`) in
    /// value position is deferred — the production stops at the
    /// preceding Ident when `::` is followed by `<`.
    PathExpr,
    /// `( Expr )` — purely a grouping node. Carries the parentheses as
    /// token children so the formatter can preserve user intent;
    /// downstream passes that don't care about grouping (typechecker,
    /// interpreter) unwrap one level. Slice 10.
    ParenExpr,
    /// `Callee ArgList` — function-call expression. `Callee` is any
    /// expression with sufficient binding power (postfix slot, left
    /// binding 70), most commonly a [`PathExpr`] or a [`MemberExpr`].
    /// Slice 10.
    CallExpr,
    /// `( Expr (, Expr)* ,? )` argument list inside a [`CallExpr`].
    /// Wrapped in its own node so the AST's `args()` accessor has one
    /// span to point at, mirroring [`ParamList`] on the declaration
    /// side. Slice 10.
    ArgList,
    /// `Receiver . Ident` — field / method access in value position
    /// per the four-symbol rule (`.` is value access; `::` is path).
    /// The right-hand side is restricted to a single Ident; chained
    /// access (`a.b.c`) is built by the postfix loop, not by a
    /// multi-segment `MemberExpr`. Slice 10.
    MemberExpr,
    /// Prefix unary expression. Slice 10 ships `-` only (numeric
    /// negation); `not` is a boolean keyword and lives in the deferred
    /// boolean algebra (see `docs/impl/03-parser.md`). Right-binding
    /// power 60 — binds tighter than every infix in the table so
    /// `-a * b` parses as `(-a) * b`.
    UnaryExpr,
    /// Infix binary expression. Slice 10 covers `*` `/` `%` `+` `-`
    /// `<` `<=` `>` `>=` `==` `!=` per the Pratt table in
    /// `docs/impl/03-parser.md#pratt-precedence-table`. Boolean-keyword
    /// operators are intentionally excluded and emit E0047 until their
    /// precedence is enumerated in syntax.md.
    BinaryExpr,
    /// `let Ident (: TypeExpr)? = Expr ;` binding statement
    /// ([syntax.md#statements](../../../../docs/syntax.md#statements)).
    /// Slice 12. The binding slot is a bare `Ident` until patterns land
    /// (next slice in the cascade); the trailing `;` is mandatory.
    LetStmt,
    /// `Expr ;` expression statement inside a [`Block`]. The trailing
    /// `;` distinguishes an expression statement from the block's
    /// trailing-expression slot (which has no `;` and is the implicit
    /// return). Slice 12.
    ExprStmt,

    // -- Error / sentinel --
    /// The `Error` variant is *intentionally* shared between token-error
    /// (invalid byte sequence, malformed literal — emitted by the lexer)
    /// and node-error (parser recovery point covering one or more tokens
    /// that did not match any production). Context — `SyntaxChild::Token`
    /// vs `SyntaxChild::Node` — disambiguates.
    Error,
    Eof,
}

/// A lex token. Kind + span only; identifier text and literal values are
/// re-sliced from the source via `span` when needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token {
    pub kind: SyntaxKind,
    pub span: Span,
}
