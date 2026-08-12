//! The `SyntaxKind` enum: every distinguishable token *and* CST node kind.
//! Lives in its own module so the lexer's `lib.rs` stays under the per-file
//! line-count cap (architectural rule R3); the enum is the contract shared
//! between lexer and parser and changes with every new production, so it
//! benefits from a focused home. [`Token`](crate::Token) lives in `token.rs`.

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
    /// `(|` — opens a [`TupleType`] / [`TupleExpr`]. Locked token pair
    /// (owner 2026-07-07); lexed by maximal munch so `(|` never splits into
    /// `(` `|`.
    LParenPipe,
    /// `|)` — closes a [`TupleType`] / [`TupleExpr`]. A lone `|` is otherwise
    /// not a token (only `||` is), so `|)` is unambiguous.
    PipeRParen,

    // -- Separators --
    Comma,
    Semicolon,
    /// `:`
    Colon,

    // -- Operators --
    Eq,
    EqEq,
    BangEq,
    /// `!` — value-logical negation (B6a); maximal munch keeps `!=` a `BangEq`.
    Bang,
    /// `&&` — value-logical conjunction, short-circuit (B6a); doubled form only.
    AmpAmp,
    /// `||` — value-logical disjunction, short-circuit (B6a); doubled form only.
    PipePipe,
    LAngleEq,
    RAngleEq,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    // Bitwise/compound operator glyphs (B1): shape-only (`Operators.ck` owns
    // fixity/precedence); parser splits `>>` at a nested-generic close.
    Tilde,       // `~`
    Caret,       // `^`
    Amp,         // `&`
    Pipe,        // `|`
    PlusPlus,    // `++`
    LAngleAngle, // `<<`
    RAngleAngle, // `>>`
    /// `->`
    Arrow,
    /// `=>`
    FatArrow,
    /// `..`
    DotDot,
    /// `..=`
    DotDotEq,

    // -- Boolean keywords (recognized in slice 2+) --
    And,
    Or,
    Not,
    Is,
    IsNot,

    // -- Reserved keywords (recognized in slice 2+) --
    // NB: there is no `Assert` keyword — `Assert` is an ordinary ambient
    // effect identifier and `Assert::*` is path-expression syntax
    // (docs/assert.md). The assert *statement* form was retired with it.
    Actor,
    /// `trap` — the raise-handler keyword (`trap (Pattern) Block`); renamed
    /// from `catch` 2026-07-02 (the language never shipped `catch`).
    Trap,
    Composes,
    /// `concurrency` — the `receive` slot's tail-clause keyword
    /// (`receive<Inc>(m: Inc) -> Unit concurrency 12 { … }`): how many slots
    /// that receive's mailbox reserves (owner decision D2, 2026-08-11).
    Concurrency,
    Const,
    Data,
    Defer,
    Effect,
    Else,
    Fn,
    /// `Fn` — the [`FnType`](Self::FnType) head. A hard keyword for the reason
    /// `intrinsic` and `concurrency` are: the parser holds no source text.
    /// Distinct bytes from lowercase `fn` ([`Self::Fn`]).
    FnTypeKw,
    For,
    If,
    Impl,
    In,
    Intrinsic, // `= intrinsic` floor-fn body marker (hard keyword); gaps §3
    Let,
    Rec, // `fn rec<N> name(...)` recursion-depth marker (hard keyword); FS5.2
    Match,
    Mod,
    Mut, // `with mut`'s in-place marker — rationale in `keywords.rs`; MA3c-2a
    Newtype,
    Operator, // `operator <fixity> <glyph> { … } (…) -> R = body` decl; operators B1
    Provides,
    // `receive` keeps keyword status (owner, 2026-07-21); `spawn`/`despawn`/
    // `http` are de-keyworded — see `keywords.rs` for the rationale.
    Receive,
    Record,
    Return,
    Seed,
    State,
    Test,
    Trait,
    Type,
    Where,
    When,
    While,
    With,

    // -- Identifiers --
    Ident,

    // -- Literals --
    IntLit,
    FloatLit,
    StringLit,
    CharLit,
    /// `` `…` `` — a backtick **pattern literal**: one opaque, raw span (no
    /// escapes); slice 8's engine parses the DSL inside (`plan_literals` §3).
    PatternLit,
    /// An **exotic literal** the injected [`crate::LiteralMatcher`] claimed
    /// (`#12121200`; `plan_literals` §5) — one token, its claim span-keyed.
    TypedLit,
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
    /// `"""…"""` module prose ([modules.md](../../../../docs/modules.md)) —
    /// the mandatory header narrative; one opaque multi-line trivia token.
    ProseBlock,

    // -- Parser node kinds (never emitted by the lexer) --
    /// Root node of a parsed `.ck` (or `.ckh`) file. Always present even
    /// for an empty file: an empty `SourceFile` containing only trivia
    /// and Eof is the well-formed empty-program tree.
    SourceFile,
    /// `mod Name` header line — the first non-trivia construct in every
    /// CkLang file ([modules.md](../../../../docs/modules.md)). A provider
    /// module's header carries an optional [`ProvidesClause`] child naming
    /// the effect it implements.
    ModuleHeader,
    /// `provides TypePath GenericArgs?` — the optional clause on a
    /// [`ModuleHeader`] marking the file a provider module for an effect's
    /// operation contract ([effects.md#production-providers](../../../../docs/effects.md#production-providers)).
    /// The clause hangs off the file header (v1 ships no nested `mod { … }`
    /// blocks) and reuses the [`ImplDecl`] shape — a [`TypePath`] head plus an
    /// optional [`GenericArgs`] (`Alloc<Ctx>`). Name-uniqueness and
    /// operation-mirroring are later semantic passes; the parser captures the
    /// shape. Slice 28.
    ProvidesClause,
    /// `record Name <Generics>? <Composes>? { Field* }` declaration
    /// ([records.md](../../../../docs/records.md)). Slice 5.
    RecordDecl,
    /// One `name: TypeExpr` slot inside a `RecordDecl` body (defaults `= expr`
    /// arrive with the expression parser). Shared by the named-field variant
    /// shape inside [`VariantNamed`] and by a [`TraitDecl`] body field
    /// (`trait Identified { id: u64 }`), so record, data-variant, and trait
    /// fields all project through one node ([traits.md](../../../../docs/traits.md#trait-fields)).
    RecordField,
    /// `type Name <Generics>? = TypeExpr` — a type **alias** (no new
    /// entity); `type Id = u64` makes `Id` and `u64` interchangeable. RHS is
    /// any [`TypeExpr`] / [`UnionType`]. Q4 lock, [types.md](../../../../docs/types.md).
    TypeAliasDecl,
    /// `newtype Name <Generics>? <Composes>?` — an opaque-bodied primitive
    /// with type-level params: no body (unlike [`RecordDecl`]); an optional
    /// [`ComposesClause`] mixes in traits only. Q4 lock, [types.md](../../../../docs/types.md).
    /// Scalar-leaf forms (slice 2) add a [`LeafAttrs`] block or `= TypeExpr` alias.
    NewtypeDecl,
    /// `{ size: 8, signed: true, float: false }` machine-attribute block on a
    /// scalar leaf `newtype` (slice 2): opaque metadata, NOT a field record.
    LeafAttrs,
    /// One `Ident : (IntLit | TrueKw | FalseKw)` entry in a [`LeafAttrs`] block.
    LeafAttr,
    /// `where TypeExpr is TypeExpr (, …)*` — a generic constraint clause on a
    /// [`FnDecl`]; predicates kept flat. Q6 lock, [traits.md](../../../../docs/traits.md).
    WhereClause,
    /// `Expr with Expr` — record copy-override (`p with { x: 3.0 }`) or
    /// projection (`{}::<Admin> with u`); [records.md](../../../../docs/records.md).
    WithExpr,
    WithMutExpr, // `Expr with mut Expr` — `with`'s in-place form (docs/syntax.md · Mutation); MA3c-2a
    /// `state` in value position — the actor's `state { … }` record, reachable
    /// as a value from any slot body (owner, 2026-07-22: state is "global" for
    /// the actor). Wraps the `state` keyword token; `state.field` is a
    /// [`MemberExpr`] over it and `state with mut { … }` a [`WithMutExpr`].
    StateExpr,
    /// `data Name <Generics>? <Composes>? { Variant (, Variant)* ,? }`
    /// declaration ([types.md](../../../../docs/types.md)). Slice 6; the
    /// optional [`ComposesClause`] reuses the record-side production
    /// verbatim — `data TaskErr composes Error { ... }` is the canonical
    /// error shape, and per [types.md](../../../../docs/types.md) the clause
    /// is carried onto each variant record during lowering (so
    /// `composes Error` contributes the error header to every variant). The
    /// parser captures the clause shape; the per-variant distribution is a
    /// lowering concern, the same way `data`-is-sugar leaves the surface
    /// form intact.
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
    /// A **type-level value expression** in a generic-argument slot — the
    /// arithmetic sublanguage `sa + sb` in `String<sa + sb>` (OQ#25); a
    /// precedence-built tree nesting operands under child `GenericValueExpr`s.
    GenericValueExpr,
    /// `:: < TypeExpr (, TypeExpr)* ,? >` — value-position type-argument
    /// list ("turbofish") on a [`PathExpr`] segment, per
    /// [syntax.md#disambiguating--from-comparison](../../../../docs/syntax.md#disambiguating--from-comparison).
    /// Wraps a `Colon2` token plus an inner [`GenericArgs`] node so the
    /// existing type-argument shape is reused verbatim — the only thing
    /// turbofish adds is the leading `::` that disambiguates value-
    /// position generics from comparison. Stays out of type position:
    /// type references use the bare `< TypeExpr,* >` form already covered
    /// by [`GenericArgs`]. Slice 24.
    Turbofish,
    /// The **coercion turbofish** target `::T` — the letter-led value
    /// coercion surface `<value>::Type` (`plan_values_02.md` §1b, turbofish
    /// slice). Distinct from [`Turbofish`] (`::<…>`, specialization): a
    /// `CoercionTarget` wraps a `Colon2` token plus a single [`TypeExpr`]
    /// naming the whole target type (`1::u8`, `"hi"::String`,
    /// `[]::List<Int, 2>`). It attaches as a trailing child of a value-primary
    /// node (a `Literal` or `ListExpr`) exactly where a `Turbofish` would; the
    /// two-surface split is the FIRST character after `::` (a `<` opens a
    /// `Turbofish`, a letter opens a `CoercionTarget`). Inside the target's
    /// [`TypeExpr`] a `<` is an ordinary generic opener (type context), the
    /// contained resolution of the angle-bracket ambiguity.
    CoercionTarget,
    /// `composes Ident (, Ident)*` clause on a record *or* data
    /// declaration ([records.md#trait-participation](../../../../docs/records.md),
    /// [types.md](../../../../docs/types.md)). One production serves both:
    /// `record Pair composes Show` and `data TaskErr composes Error` share
    /// this node kind.
    ComposesClause,
    /// Any type reference position. Wraps a [`TypePath`] plus an
    /// optional [`GenericArgs`]. Wrapping every type in `TypeExpr`
    /// keeps the AST projection uniform across field/return/param
    /// positions.
    TypeExpr,
    /// `TypeExpr (or TypeExpr)+` — an `or`-union in type position
    /// (`Task or TaskErr`, `String or EmptyString`, `Error or NoCause`),
    /// per [types.md](../../../../docs/types.md#data-is-sugar-over-records--or-unions)
    /// and [syntax.md](../../../../docs/syntax.md#boolean-keywords-in-types-and-constraints)
    /// ("in type position, only `or` produces a type (a union)"). Wraps
    /// two or more [`TypeExpr`] members joined by `Or` keyword tokens.
    /// A single type stays a bare [`TypeExpr`] with **no** `UnionType`
    /// wrapper, so only a genuine union pays for the extra node (the same
    /// "wrap only when the operator is present" rule [`BinaryExpr`] and
    /// [`ExprStmt`] follow). The fold is greedy and lookahead-free: in every
    /// type position a following `or` can only continue the union, so there is
    /// no value-vs-type `or` ambiguity. `and` / `not` / `is` stay
    /// constraint/predicate-only and never enter type position.
    UnionType,
    /// A bare `_` standalone type — the `Error` existential in `trap(e: _)`, `Unknown` elsewhere (TY8).
    WildcardType,
    /// `(| T, U |)` / `(| a: T, b: U |)` — the structural `Tuple` **type**
    /// (owner 2026-07-07): the compiler-known positional, heterogeneous,
    /// variadic-arity product with optional component labels. Direct `Ident`
    /// token children are labels (each followed by `:`); each component's type
    /// is a child [`TypeExpr`] / [`UnionType`]. Identity is structural (by
    /// ordered component types), and it lowers by the generic value-type law —
    /// an unnamed `record` over its ordered fields (`Types.ck`).
    TupleType,
    /// `Fn(T, U) -> R` — the **function type** (type position only). Children:
    /// the parameter types in order, then the return type LAST (`-> R` is
    /// mandatory, so the child list's arity is unambiguous). The lifted
    /// `ck_types::Ty::Fn` is opaque/unsizable — nameable, never storable.
    FnType,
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
    /// `concurrency IntLit` — the [`ReceiveSlot`] tail clause declaring how many
    /// slots that receive's mailbox reserves (owner decision D2, 2026-08-11).
    /// Slot METADATA: the §2a desugar reads it to size the mailbox and it never
    /// reaches the generated `Receive<T, M>` method, so the trait's arity and
    /// the coherence row are untouched. Omitted means 4.
    ConcurrencyClause,
    /// `{ Expr? }` block body of a [`FnDecl`] / impl method / nested
    /// expression. Slice 7 placed the brace-balanced token bag; slice
    /// 11 replaced that with structured `{ Expr? }` parsing and made
    /// `Block` a primary expression so nested blocks (`{ { 1 } }`)
    /// share one CST shape with fn bodies. Statements (`let`, `defer`,
    /// `return`, `assert`) fill the empty `Stmt*` slot in slice 12 per
    /// the dependency cascade in
    /// [docs/impl/03-parser.md](../../../../docs/impl/03-parser.md).
    Block,
    IntrinsicBody, // `= intrinsic` body of a `FnDecl` (`=` + `intrinsic`); floor fn, gaps §3
    /// `= Expr` — the general expression-bodied `FnDecl`: `fn f(...) -> R = expr`
    /// (owner 2026-07-11). Wraps the `=` token plus the body expression; the
    /// expr is type-checked against the declared return type `R` and is the
    /// function's body. Sibling of [`IntrinsicBody`] and [`Block`] — one of the
    /// three fn-body forms.
    ExprBody,
    /// `operator <fixity> <glyph> { OperatorFieldList } ParamList ReturnType
    /// ExprBody` — a declaration that IS the operator table (operators B1,
    /// `plan_operators.md` §1); fixity word + glyph token are direct children.
    OperatorDecl,
    OperatorFieldList, // `{ precedence: N, trait: T, }` fields of an `OperatorDecl`
    OperatorField,     // one `Ident : value` field
    /// `rec < IntLit >` recursion-depth marker between `fn` and the name of a
    /// [`FnDecl`] (`fn rec<10> fib(...)`): reserves `N + 1` stack frames.
    /// FS5.2 — [docs/impl/memory-model/arenas.md](../../../../docs/impl/memory-model/arenas.md).
    RecBound,
    /// `< IntLit >` mandatory `while` iteration bound — [`SyntaxKind::RecBound`]'s iterative twin (MA1.1); bare `while` = E0123.
    WhileBound,
    /// `trait Name <Generics>? <Composes>? { (TraitMethod | RecordField)* }`
    /// top-level declaration; a body interleaves method signatures and fields
    /// (`trait Identified { id: u64 }`, [traits.md](../../../../docs/traits.md#trait-fields)).
    /// Type parameters use ordinary generic names (no privileged `Self`, locked 2026-05-21).
    TraitDecl,
    /// `const Name : TypeExpr` — a **trait** const member: a required slot with
    /// a mandatory type and **no** initializer, the value filled per type by an
    /// [`ImplConst`] (`plan_literals` §2). Block-style, no `;`.
    TraitConst,
    /// `const Name (: TypeExpr)? = Expr` — an **impl** const member filling a
    /// [`TraitConst`] slot: optional type, mandatory initializer, block-style
    /// (`plan_literals` §2).
    ImplConst,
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
    /// `const Name : TypeExpr = Expr ;` module-level constant declaration
    /// ([modules.md](../../../../docs/modules.md)). Slice 25. The type
    /// annotation is mandatory — there is no inference at module
    /// boundaries, mirroring the no-default / mandatory-annotation rule on
    /// [`Param`]. The value slot is any [`crate::SyntaxKind::Expr`] via the
    /// slice-10 Pratt parser, so `const MAX: Int = 4 * 1024;` parses for
    /// free. The trailing `;` is the statement terminator, uniform with
    /// [`LetStmt`] — a module-level `const` is a binding, and bindings end
    /// in `;`.
    ConstDecl,
    /// `effect Name <Generics>? { EffectOp* }` top-level declaration
    /// ([effects.md#effect-declarations](../../../../docs/effects.md#effect-declarations)).
    /// Slice 26. An effect body holds operation *signatures* only — the
    /// bundled `test { }` mock block ([effects.md#the-test-block](../../../../docs/effects.md#the-test-block))
    /// lands in slice 27, so slice 26 recovers over a `test` block the same
    /// way [`TraitDecl`] recovers over a stray inner block. Marker effects
    /// (`effect Alloc<Ctx> { test { state {} } }`) have no operations — an
    /// empty effect body is well-formed. The mandatory-`test`-block rule
    /// and project-global name uniqueness ([effects.md#name-uniqueness](../../../../docs/effects.md#name-uniqueness))
    /// are semantic checks for a later pass, not the parser's job.
    EffectDecl,
    /// One operation-signature slot inside an [`EffectDecl`] body. Shape is
    /// `fn Name <Generics>? ( Params ) ReturnType? EffectClause?` — a
    /// [`FnDecl`] minus the body, structurally identical to [`TraitMethod`]
    /// but a distinct node kind so the AST projection's `operations()`
    /// accessor is separate from a trait's `methods()` and the
    /// grammatical context (operation vs trait method) stays greppable.
    /// Effect declarations are the one place op-name overloads are allowed
    /// ([effects.md#overloads](../../../../docs/effects.md#overloads--the-only-place-they-are-allowed)),
    /// but the carve-out is semantic — the parser accepts repeated op
    /// names without comment and the resolver enforces the rule. Slice 26.
    EffectOp,
    /// `test fn Name ...` — a top-level test function per
    /// [effects.md#writing-tests](../../../../docs/effects.md#writing-tests).
    /// A test function is "the same `fn` as any other function, prefixed by
    /// the `test` keyword", so [`TestDecl`] wraps the `test` keyword token
    /// plus a nested [`FnDecl`] — the fn machinery (params, return type,
    /// effect clause, block body) is reused verbatim and the AST projection
    /// reads the inner `FnDecl` accessors. The wrapper marks "this is a
    /// test" so the resolver runs it in test mode and wires its parameters
    /// to mock providers; that semantic is out of the parser's scope.
    /// Slice 27.
    TestDecl,
    /// `test { TestMember* }` — the bundled mock block inside an
    /// [`EffectDecl`] (and, from slice 29, an actor) body per
    /// [effects.md#the-test-block](../../../../docs/effects.md#the-test-block).
    /// Members are a [`StateBlock`], operation bodies (full [`FnDecl`]
    /// nodes — a test op has a body, unlike an [`EffectOp`] signature), and
    /// [`SeedFn`] test-only helpers. The block is mandatory on every effect
    /// (mocks are part of the contract), but that rule is semantic — the
    /// parser only captures the shape. Slice 27 handles the effect-context
    /// member set; the actor slots (`spawn` / `receive` / `despawn`) inside
    /// a test block are a slice-29 extension of the same production.
    TestBlock,
    /// `state { StateField* }` — internal mock storage inside a
    /// [`TestBlock`] that persists across operation calls within one test
    /// ([effects.md#the-test-block](../../../../docs/effects.md#the-test-block)).
    /// An empty `state {}` is well-formed (the canonical marker effect is
    /// `effect Alloc<Ctx> { test { state {} } }`). Slice 27.
    StateBlock,
    /// One slot inside a [`StateBlock`]: `Ident : TypeExpr = Expr`. Unlike
    /// a [`RecordField`] (`Ident : TypeExpr`, no value), a state field
    /// carries a **mandatory** initial value, by analogy with [`ConstDecl`]:
    /// a mock's state is a binding, and a working in-memory implementation
    /// needs its storage initialized. The value slot is any
    /// [`crate::SyntaxKind::Expr`] via the slice-10 Pratt parser, so
    /// `files: Map<Path, Bytes> = Map::new()` parses for free. Union types
    /// (`String or EmptyString`) in the field's [`TypeExpr`] now parse via
    /// the shared type-expression production (see [`UnionType`]); `_`
    /// placeholders (`List<_>`) remain deferred, a gap general to every type
    /// position, not specific to state fields. Slice 27.
    StateField,
    /// `seed fn Name ...` — a test-only setup / inspection helper inside a
    /// [`TestBlock`], not part of the production contract
    /// ([effects.md#the-test-block](../../../../docs/effects.md#the-test-block)).
    /// `seed` is a **hard keyword** ([`Seed`]) as of slice 30 (its two former
    /// identifier uses were drift and removed); the parser dispatches on
    /// [`Seed`] directly. `SeedFn` wraps a [`FnDecl`]. Slice 30.
    SeedFn,
    /// `actor Name { ActorMember* }` top-level declaration
    /// ([actors.md](../../../../docs/actors.md)). An actor is a typed bag of
    /// named slots; the body holds an [`ActorConst`], a [`ReceiveSlot`], a
    /// reused [`StateBlock`] / [`TestBlock`], and ordinary [`FnDecl`]s — the
    /// lifecycle slots `spawn` / `despawn` / `http` are ordinary `fn`s
    /// recognized **by name** at the accessor (owner, 2026-07-21), while
    /// `receive` keeps a distinct node (its `<Msg>` generic-arg binder). There
    /// is **no** `uses`/`<-`
    /// provider-binding slot: an actor's
    /// effects come from its slots' effect rows, and each effect resolves
    /// project-globally to its one provider (selected per environment by
    /// infra-as-code config) — the binding is callee-driven, not declared
    /// per actor. Slot cardinality, the mandatory-`test`-block rule, lifetime
    /// / supervision constants, and `Type::spawn` semantics are semantic
    /// checks for a later pass. Slice 29.
    ActorDecl,
    /// `const Ident = Expr` — a compile-time constant at the actor root
    /// ([actors.md#actor-lifetime](../../../../docs/actors.md#actor-lifetime)).
    /// Distinct from the module-level [`ConstDecl`] (`const N : T = E ;`): an
    /// actor const has **no** mandatory type annotation (it is inside the
    /// actor, not at a module boundary, so the type is inferred) and **no**
    /// trailing `;` (it is a block-style slot like the others). The special
    /// names `lifetime` / `supervise` / `path` are recognized by the resolver,
    /// not the parser. Slice 29.
    ActorConst,
    /// `fn? receive GenericArgs ( Pattern ) ReturnType? EffectClause?
    /// ConcurrencyClause? Block` — a typed mailbox handler, one per accepted
    /// message type
    /// ([actors.md#multi-typed-receive](../../../../docs/actors.md#multi-typed-receive)).
    /// The message type is the [`GenericArgs`] (`receive<CounterMsg>`); the
    /// binder is a single untyped [`crate::SyntaxKind::Pattern`] (`(msg)`,
    /// `(_)`), not a typed [`ParamList`] — the type comes from the generic.
    /// `receive` keeps a distinct node kind (owner, 2026-07-21): its `<Msg>` is
    /// a generic-ARGUMENT (a concrete type / union dispatch key), which the
    /// text-less parser cannot route through the fn-generic-PARAMETER grammar,
    /// so `receive` stays a token-routed slot (`SyntaxKind::Receive`) with
    /// `parse_generic_args`. An optional leading `fn` is accepted for surface
    /// uniformity. `spawn` / `despawn` / `http` are ordinary [`FnDecl`]s
    /// recognized by name. Slice 29 / actor phase.
    ReceiveSlot,
    /// One literal in expression position: `IntLit`, `FloatLit`,
    /// `StringLit`, `CharLit`, `TrueKw`, or `FalseKw`. Wrapping every
    /// literal in one node kind lets the AST projection expose a single
    /// `Literal` accessor regardless of the underlying token kind, and
    /// keeps the Pratt loop free of token-kind branching at the
    /// primary level. Slice 10.
    Literal,
    /// `PathSegment (:: PathSegment)*` in value position, where each
    /// segment is `Ident Turbofish?`. Slice 10 shipped the bare form;
    /// slice 24 added the optional [`Turbofish`] tail per
    /// [syntax.md#disambiguating--from-comparison](../../../../docs/syntax.md#disambiguating--from-comparison).
    /// A single-segment bare identifier and a multi-segment path share
    /// one node kind and one AST accessor — type arguments live under a
    /// dedicated child node, so the head-ident accessor remains
    /// unchanged.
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
    /// `Receiver [ Expr ]` — indexing expression. A postfix slot in the Pratt
    /// loop on `[`, alongside `.` (member) and `(` (call); chained `xs[0][1]`
    /// folds successive postfixes (no multi-arg `xs[i, j]` in v0). The index is
    /// a full `parse_expr(0)`, so `xs[a + b]` parses for free. Slice 20.
    IndexExpr,
    /// `Receiver :: Type` — the **postfix coercion** wrapping any completed
    /// postfix expression in the letter-led `<value>::Type` coercion surface
    /// (`plan_values_02.md` §1b). The value primaries that carry their own
    /// coercion inline — a `Literal` (`8::i32`) and a `ListExpr`
    /// (`[1,2,3]::List<Int,12>`) — attach a [`CoercionTarget`] child directly;
    /// every *other* value expression (`(a + b)::usize`, `f()::T`, `a.b::T`,
    /// `xs[i]::T`) reaches the same surface through this postfix node, which
    /// wraps its receiver + a trailing [`CoercionTarget`]. A bare-path receiver
    /// (`x::u8`, `Mod::member`) never produces this node — the path parser
    /// consumes its own `::` segments, and the value-vs-access split is settled
    /// at resolution (§1b). The `::<…>` SPECIALIZATION turbofish is a distinct
    /// surface and is not folded here.
    CoercionExpr,
    /// Prefix unary expression. Slice 10 ships `-` only (numeric
    /// negation); `not` is a boolean keyword and lives in the deferred
    /// boolean algebra (see `docs/impl/03-parser.md`). Right-binding
    /// power 60 — binds tighter than every infix in the table so
    /// `-a * b` parses as `(-a) * b`.
    UnaryExpr,
    /// `[ Expr (, Expr)* ,? ]` — list-literal expression per
    /// [syntax.md#list-patterns](../../../../docs/syntax.md#list-patterns). `[]`
    /// is the empty-list literal (element type inferred from context). Mirrors
    /// the [`ListPattern`] grammar shape but with expression children and no
    /// rest sigil; a `parse_primary` `LBracket` primary that composes with the
    /// Pratt operators. Slice 18.
    ListExpr,
    /// `(| e1, e2 |)` / `(| a: e1, b: e2 |)` — the structural `Tuple`
    /// **literal** (owner 2026-07-07): positional, heterogeneous, with optional
    /// component labels. Direct `Ident` token children are labels (each
    /// followed by `:`); each component value is a child expression node. The
    /// type-position twin is [`TupleType`]; the literal lowers by the generic
    /// value-type law (a positional word-sequence over its ordered components).
    TupleExpr,
    /// `PathExpr { RecordExprField (, RecordExprField)* ,? }` — record-literal
    /// expression per [records.md#construction](../../../../docs/records.md#construction).
    /// Wired as a postfix slot in `expr.rs`'s Pratt loop on `{`, behind a
    /// lookahead disambiguator that distinguishes record literals from the
    /// surrounding block-bodied control flow (`match scrutinee { ... }`,
    /// `for x in iterable { ... }`, future `while` / `if`): the body must
    /// open with `Ident :` and the field-value must close on `,` or `}`
    /// at brace depth 0 (an `->` first means "match arm", not record
    /// literal). The lookahead-budget rationale mirrors slice-17's
    /// lambda-vs-paren scan in `lambda.rs`. Slice 19. Pun shorthand
    /// (`Point { x }`) is intentionally not in the grammar: the `:` is
    /// the discriminator, so every field is `Ident : Expr`.
    RecordExpr,
    /// `{ RecordExprField (, RecordExprField)* ,? }` payload on a
    /// [`RecordExpr`]. Wrapped in its own node so the AST projection's
    /// `fields()` accessor has one span to point at — mirrors
    /// [`FieldPatternList`] on the pattern side and [`ArgList`] on
    /// calls. Slice 19.
    RecordExprFieldList,
    /// One slot inside a [`RecordExprFieldList`]: `Ident : Expr`. No
    /// pun-shorthand form — slice 19 locked the discriminator on the
    /// presence of `:`, so every field carries an explicit value. The
    /// wrapper is unconditional so a later slice can extend it (rest
    /// sigil for spread-update, default-marker, etc.) without retouching
    /// the AST projection. Slice 19.
    RecordExprField,
    /// Infix binary expression. Slice 10 covers `*` `/` `%` `+` `-`
    /// `<` `<=` `>` `>=` `==` `!=` per the Pratt table in
    /// `docs/impl/03-parser.md#pratt-precedence-table`. The TY7-front-end
    /// slice (locked 2026-06-03) adds the type-algebra logical `and` /
    /// `or` at the loosest tier — they reuse this node kind, discriminated
    /// by the operator token.
    BinaryExpr,
    /// `Expr is [not] TypeExpr` — value-position type test (`Bool`); single
    /// `TypeExpr` right child. Locked 2026-06-03 (`docs/impl/03-parser.md`).
    TypeTestExpr,
    /// `Expr .. Expr` (exclusive) or `Expr ..= Expr` (inclusive) — infix
    /// range expression per [syntax.md](../../../../docs/syntax.md). Pratt loop,
    /// post-arithmetic tier (bp `(35, 36)`); a separate node kind from
    /// [`BinaryExpr`] for its `lo()` / `hi()` / `inclusive()` accessors. Infix
    /// only — prefix / postfix / bare `..` are out of scope; the pattern-side
    /// `..` rest sigil is [`RestPattern`]. Missing RHS reuses E0048. Slice 23.
    RangeExpr,
    /// `let Pattern = Expr ;` binding statement
    /// ([syntax.md#statements](../../../../docs/syntax.md#statements)).
    /// Slice 12 shipped the slot as a bare `Ident` with an optional
    /// `: TypeExpr` annotation; slice 13 generalized both into the
    /// pattern grammar — `let x: Int = 5;` is now a [`LetStmt`]
    /// containing a [`TypeAssertPattern`], and `let Point { x, y } = p;`
    /// is a [`LetStmt`] containing a [`ConsPattern`]. The trailing `;`
    /// is mandatory.
    LetStmt,
    /// `Expr ;` expression statement inside a [`Block`]. The trailing
    /// `;` distinguishes an expression statement from the block's
    /// trailing-expression slot (which has no `;` and is the implicit
    /// return). Slice 12.
    ExprStmt,
    /// One literal in pattern position: `IntLit`, `FloatLit`, `StringLit`,
    /// `CharLit`, `TrueKw`, or `FalseKw`. Wrapping every literal in one
    /// pattern node mirrors how the expression side wraps literals in
    /// [`Literal`] — consumers walk the pattern tree with one accessor
    /// regardless of the underlying token. Slice 13.
    LiteralPattern,
    /// Single bare `Ident` in pattern position. Covers both name bindings
    /// (`let x = ...`) and no-payload variant references (`None`,
    /// `EmptyString`); the resolver disambiguates by case + scope. Slice
    /// 13. Multi-segment paths (`FileErr::NotFound`) parse as a
    /// [`ConsPattern`] with a multi-segment [`PathExpr`] head and no
    /// payload — the wrapper is unconditional so payload-bearing and
    /// path-only constructor patterns share one AST projection.
    IdentPattern,
    /// `_` in pattern position per
    /// [syntax.md#the-wildcard-_](../../../../docs/syntax.md#the-wildcard-_).
    /// Slice 13. The wildcard's pattern node is distinct from the
    /// future type-position wildcard so a single AST visitor walks
    /// "all pattern wildcards" without crossing into type expressions.
    WildcardPattern,
    /// `[ ListPatternElem (, ListPatternElem)* ,? ]?` — Haskell-style
    /// list pattern per
    /// [syntax.md#list-patterns](../../../../docs/syntax.md#list-patterns).
    /// Empty form `[]` is well-formed and matches the empty list.
    /// Elements are either ordinary [`Pattern`]-shaped nodes or
    /// [`RestPattern`]s; up to one `RestPattern` is conventionally
    /// well-formed but the parser does not enforce uniqueness — that
    /// check belongs to the resolver / pattern checker. Slice 13.
    ListPattern,
    /// Constructor pattern: a [`PathExpr`] head optionally followed by a
    /// [`PatternArgList`] (`Some(x)`, positional variant) or a
    /// [`FieldPatternList`] (`Point { x, y }`, record-shaped). A
    /// payload-less form (`None`, `FileErr::NotFound`) is also a
    /// `ConsPattern` whenever the path has more than one segment; a
    /// single-segment payload-less form parses as [`IdentPattern`]
    /// because the parser cannot distinguish a binding from a
    /// no-payload variant on syntax alone. Slice 13. The same shape
    /// covers record-construction-style patterns and named-field
    /// variant patterns: the design from
    /// [records.md#shared-field-syntax](../../../../docs/records.md#shared-field-syntax)
    /// is one structured-field syntax across the language.
    ConsPattern,
    /// `( Pattern (, Pattern)* ,? )` payload on a positional
    /// [`ConsPattern`]. Wrapped in its own node so the AST projection's
    /// `args()` accessor has one span to point at — mirrors
    /// [`ArgList`] for calls and [`ParamList`] for declarations. Slice 13.
    PatternArgList,
    /// `{ FieldPattern (, FieldPattern)* ,? }` payload on a named-field
    /// [`ConsPattern`]. The `..` rest sigil appears as a [`RestPattern`]
    /// inside this list, matching the design from
    /// [records.md#deconstruction](../../../../docs/records.md#deconstruction).
    /// Slice 13.
    FieldPatternList,
    /// One slot inside a [`FieldPatternList`]: either `Ident` (pun
    /// shorthand — the field's value-pattern is a fresh binding of the
    /// same name) or `Ident : Pattern` (explicit binding with a nested
    /// pattern). The pun form mirrors the construction-side shorthand
    /// from [records.md#pun-shorthand](../../../../docs/records.md#pun-shorthand).
    /// Slice 13.
    FieldPattern,
    /// `..` (possibly with a trailing binder `..xs`) — the rest sigil
    /// used inside [`ListPattern`] and [`FieldPatternList`]. One sigil,
    /// one job ("everything else here"), per the cross-pattern
    /// consistency rule in
    /// [syntax.md#list-patterns](../../../../docs/syntax.md#list-patterns).
    /// Slice 13.
    RestPattern,
    /// `Pattern : TypeExpr` — type-asserting pattern per the design
    /// referenced from [03-parser.md · Pattern parsing](../../../../docs/impl/03-parser.md#pattern-parsing).
    /// Greedy at top-level pattern positions; inside a
    /// [`FieldPattern`] the `:` is the field separator (consumed before
    /// the value pattern is parsed), so the inner pattern never sees
    /// it. Slice 13 subsumes the slice-12 [`LetStmt`] `: TypeExpr`
    /// annotation slot — one mechanism (type-asserting patterns)
    /// instead of two.
    TypeAssertPattern,
    /// `match Expr { MatchArm* }` expression
    /// ([syntax.md#pattern-guards-with-when](../../../../docs/syntax.md#pattern-guards-with-when),
    /// match arms in the worked examples throughout `syntax.md`).
    /// Slice 14 adds match as a primary expression so it composes with
    /// the slice-10 Pratt operators (`match x {} + 1` parses as
    /// `BinaryExpr(MatchExpr, +, Literal)` per the uniform "every
    /// expression form is a primary" rule). The scrutinee is parsed via
    /// [`crate::SyntaxKind::Expr`]-style `parse_expr(0)`; arms are the
    /// only allowed body content.
    MatchExpr,
    /// One arm inside a [`MatchExpr`] body. Shape is
    /// `Pattern WhenGuard? -> Expr ,?` — the trailing comma is optional
    /// for the last arm (and on every arm in v0; uniform with how every
    /// other list in the language treats trailing commas). The arrow
    /// uses the same `Arrow` token as `fn` return types (`->`); the
    /// arm body is any expression. Slice 14.
    MatchArm,
    /// `when Expr` predicate suffix on a [`MatchArm`]
    /// ([syntax.md#pattern-guards-with-when](../../../../docs/syntax.md#pattern-guards-with-when)).
    /// Parsed as part of [`MatchArm`] — the production has no caller
    /// outside match arms today (let-bindings cannot carry a guard).
    /// The guard expression is observation-free per the design doc, but
    /// effect enforcement is a resolver / type-checker concern; the
    /// parser only captures the syntactic shape. Slice 14.
    WhenGuard,
    /// `if Expr Block ElseBranch?` — value-producing conditional
    /// expression per [syntax.md](../../../../docs/syntax.md). Wired as a
    /// [`crate::SyntaxKind::Expr`]-style primary in `expr.rs` so it
    /// composes with every slice-10 Pratt operator (`if c { 1 } else { 2 } + n`
    /// parses as `BinaryExpr(IfExpr, +, PathExpr)`, mirroring how
    /// [`MatchExpr`] and [`Block`] became primaries). The condition is
    /// any expression — `{` is not in the slice-10 postfix/infix tables,
    /// so the condition parse stops cleanly at the body brace without
    /// lookahead, the same trick that lets `match` and `for` keep their
    /// scrutinee / iterable slot brace-free. The then-branch reuses the
    /// slice-11 [`Block`]; the optional else-branch lives in its own
    /// [`ElseBranch`] wrapper. Slice 21.
    IfExpr,
    /// `else (IfExpr | Block)` — trailing branch of an [`IfExpr`]. The
    /// wrapper makes the optional slot a single visible child so AST
    /// projections expose `else_branch()` without an Option-walker; the
    /// `else if` chain falls out for free because the inner production is
    /// another [`IfExpr`] (recursion handles arbitrary-depth chains, no
    /// special `ElseIfBranch` node). Slice 21.
    ElseBranch,
    /// `while WhileBound Expr Block` — the bounded loop STATEMENT
    /// ([syntax.md#loops](../../../../docs/syntax.md#loops)). Block-bodied
    /// beside [`SyntaxKind::ForStmt`] (dispatched from
    /// `try_parse_stmt_keyword`): the closing `}` is the statement
    /// terminator, no `;` — iteration is a statement for BOTH loop forms.
    /// The condition is brace-free for the same reason `match`'s scrutinee
    /// and `for`'s iterable are (`{` is not in the postfix/infix tables).
    /// Slice 22 as a `Unit`-valued primary EXPRESSION; re-homed as this
    /// statement at MA1.1b (2026-07-03) — the expression production is
    /// retired.
    WhileStmt,
    /// `trap ( Pattern ) Block` — installs a typed raise handler for
    /// the remainder of the enclosing lexical scope (`catch` renamed
    /// `trap`, docs/decisions/decisions-error-and-type-model.md §0, 2026-07-02).
    /// The binder slot reuses the slice-13 pattern grammar — the
    /// canonical shape is a [`TypeAssertPattern`] (`e: Err<T>`), but the
    /// parser accepts any pattern and lets the resolver/type-checker
    /// enforce the `Err<T>`-shaped contract. Slice 15.
    TrapStmt,
    /// `defer Expr ;` — registers an expression to run on every exit
    /// path of the enclosing scope per
    /// docs/errors.md (defer). The
    /// trailing `;` keeps the statement terminator rule uniform with
    /// [`LetStmt`] / [`ExprStmt`]; a multi-statement defer body uses the
    /// slice-11 block-as-primary form (`defer { ... };`). Slice 15.
    DeferStmt,
    /// `return Expr? ;` — explicit early return per
    /// [syntax.md#statements](../../../../docs/syntax.md#statements).
    /// The expression slot is optional: `return;` in a `-> Unit`
    /// function is shorthand for `return ();`. First-return-wins
    /// semantics are a resolver / interpreter concern; the parser only
    /// captures the syntactic shape. Slice 15.
    ReturnStmt,
    // NB: there is no `AssertStmt` — `assert` is no longer a statement
    // keyword. `Assert::guard(p)` / `Assert::check(p, hint)` parse as
    // ordinary call-expressions (an `ExprStmt`); the narrowing recognizer
    // for `Assert::guard` is a later-stage concern. See docs/assert.md.
    /// `for Pattern in Expr Block` — iterate `Expr` and bind each element
    /// to `Pattern` inside `Block`
    /// ([syntax.md#loops](../../../../docs/syntax.md#loops)). The binder
    /// reuses the slice-13 pattern grammar (so `for (k, v): TupleEntry in entries`
    /// or `for FileErr::NotFound in errs` parse for free with whichever
    /// pattern shapes the cascade currently supports); the iterable slot
    /// is any expression that the slice-10 Pratt parser stops at the body
    /// brace (`{` is not in the postfix/infix tables); the body reuses
    /// the slice-11 [`Block`]. The closing `}` is the statement terminator
    /// — no trailing `;` — mirroring [`TrapStmt`]. Slice 16 closes the
    /// parser cascade locked 2026-05-21
    /// ([`docs/impl/03-parser.md#expression-parsing`]).
    ForStmt,
    /// `LambdaParamList => Expr` — anonymous-function literal (a
    /// [`Self::parse_primary`] branch; body is any expression or a [`Block`]).
    /// Slice 17, [syntax.md#lambda-syntax](../../../../docs/syntax.md#lambda-syntax).
    LambdaExpr,
    /// `( ( LambdaParam (, LambdaParam)* ,? )? )` — a [`LambdaExpr`]'s params.
    /// Distinct from [`ParamList`] because lambda params infer their types
    /// (no mandatory `: TypeExpr`). Slice 17.
    LambdaParamList,
    /// One parameter slot inside a [`LambdaParamList`]: a bare `Ident` (type
    /// inferred from context in v0). Slice 17.
    LambdaParam,

    // -- Error / sentinel --
    /// The `Error` variant is *intentionally* shared between token-error
    /// (invalid byte sequence, malformed literal — emitted by the lexer)
    /// and node-error (parser recovery point covering one or more tokens
    /// that did not match any production). Context — `SyntaxChild::Token`
    /// vs `SyntaxChild::Node` — disambiguates.
    Error,
    Eof,
}
