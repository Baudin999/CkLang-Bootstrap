//! Owned expression HIR — the lowered, "how it will run" view of a body.
//!
//! "The CST is what we wrote; the HIR is how it will run." The CST
//! (`ck_syntax`) plus the resolver's span-keyed side-tables remain the
//! *source-faithful* view the editor consumes; the owned tree here is the
//! *lowered* view the type checker and runtime consume. A dedicated lowering
//! pass (`ck_resolve::lower`) projects a resolved body's CST into this tree.
//!
//! PROJECTION INVARIANT: every node carries its source [`Span`]. A node
//! synthesized by a later desugaring pass inherits the span of the surface
//! construct it lowers from, so a type error, runtime panic, or failed assert
//! always points back at real source — "where in the language we made a booboo."

use crate::{ItemRef, LocalId, OpId, Symbol, TypeId};
use ck_span::Span;

/// A node in one body's expression arena. Scoped to that [`Body`]; never
/// compared across bodies. Allocated densely during lowering, and the key the
/// type checker's per-expression results are stored against. (Same derives the
/// `define_id!` handle macro gives the declaration-level ids.)
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ExprId(pub u32);

/// What a value-position reference resolves to — the outcome name resolution
/// (`ck_resolve`) computes for a path in a body, carried on the
/// [`ExprKind::Ref`] node it belongs to. Every variant is a `ck_hir` handle, so
/// the type lives in the substrate rather than in the resolver.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Resolution {
    /// A body-local binder (`let`, parameter, pattern binding).
    Local(LocalId),
    /// A module-level declaration (`fn` / `record`/`data` / `const`), in this
    /// module or — via a qualified path — another.
    Item(ItemRef),
    /// An effect operation reached through a qualified path (`Log::info`).
    Op(OpId),
    /// A data-type variant reached through a qualified path
    /// (`Maybe::None`, `Color::Red`). Carries the **variant's** own
    /// [`TypeId`] — the nominal record the value-position reference names —
    /// per the locked "data is sugar over records + or-unions" rule
    /// (`docs/impl/type-system/type-representation.md#data-is-tagging-not-a-subtype-lattice`).
    /// The parent's id is reachable via [`crate::Interner::variant_parent`]
    /// for stages that need it (the type lift's union expansion, the
    /// variant-turbofish reader).
    Variant(TypeId),
    /// No binder and no declaration; the resolver already diagnosed it.
    Unresolved,
}

/// The syntactic kind of a literal. The literal's *value* is recovered from its
/// span when needed — the interpreter parses it, and the checker reads the text
/// to split `""` (`EmptyString`) from a non-empty `String` — so lowering
/// records only the kind, not a parsed value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lit {
    Int,
    Float,
    Str,
    Char,
    Bool,
    /// A backtick-delimited **pattern literal** (`` `<rgb: hex{6}>` ``,
    /// `plan_literals` §3). Its textual value is the opaque span between the
    /// backticks — the bounded-regular engine of slice 8 parses it later. It is
    /// a string-shaped value (a `Pattern` is a `newtype` over `String<256>`),
    /// so it lowers like a `Str`; the checker self-types it fail-soft to
    /// `Unknown` (it names no nominal type — the sigil→type table stays
    /// forbidden, `plan_literals` §0), coercing to its declared type at the
    /// const-annotation site.
    Pattern,
    /// An **exotic literal** claimed by a `newtype`'s `Literal` claim
    /// (`#12121200` → `Color`, `2026-07-20` → `Date`; `plan_literals` §5). The
    /// lexer matched it against the settled `LiteralClaims` table (a generic,
    /// content-free engine — the sigil→type table stays forbidden, §0) and the
    /// driver resolved the claim to the newtype's [`TypeId`], carried here so the
    /// literal **self-types** to its claimed type with no by-name branch in the
    /// checker. Its textual value lives in the node's span; the second field is
    /// the **representation word** the driver's `from_literal` const-fold produced
    /// (`#12121200` → the packed `u32`, `2026-07-20` → the epoch-day count; slice
    /// 8d-i·b) — carried so lowering emits it as a single `iconst` by the generic
    /// value-type law, no runtime call. An `Unknown`-claimed (unregistered) exotic
    /// literal never reaches this variant — it lowers fail-soft to
    /// [`ExprKind::Unsupported`] instead.
    Typed(TypeId, i64),
}

/// A type-algebra logical connective — the WORD operators `and` / `or` (value
/// position, locked 2026-06-03 — `docs/impl/03-parser.md`). These are grammar,
/// not operators (owner ruling): they never dispatch through a trait and are
/// compile-time type-narrowing only, never lowered to machine code. Every OTHER
/// operator — arithmetic, comparison, bitwise, the symbol `&&` / `||` / `!` —
/// is a declared `Operators.ck` operator that desugars in the resolver: most to
/// their trait method (a [`ExprKind::MethodCall`], so no `ExprKind` of their
/// own), but the witness-less `&&` / `||` — whose declared body is an inline
/// `if a { … } else { … }` — to the dedicated [`ExprKind::ShortCircuit`] node
/// (the `if`-body carries no trait method to dispatch to, and its eager `true` /
/// `false` cannot be a manifest-read HIR `Lit` at the call site — see that
/// node's docs). The three layers stay DISTINCT (owner 2026-07-09): TYPE logical
/// = WORDS (`and`/`or`/`is`) — here; VALUE logical = SYMBOLS (`&&`/`||`) — a
/// `ShortCircuit`; bitwise = symbols — a `MethodCall`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LogicOp {
    /// Type-algebra logical conjunction (`P and Q`).
    And,
    /// Type-algebra logical disjunction (`P or Q`).
    Or,
}

/// One lowered expression node: its [`ExprKind`] and its source [`Span`] (the
/// projection — never absent).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

/// The shape of a lowered expression. Only the forms the current front-end
/// frame lowers are represented; any other surface form lowers to
/// [`ExprKind::Unsupported`], which keeps the tree total and spanned while a
/// later slice grows the real node.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ExprKind {
    /// A literal; its value is read from the node's span.
    Lit(Lit),
    /// A resolved value reference (a path), carrying the resolver's outcome.
    Ref(Resolution),
    /// `callee(args…)`.
    Call {
        /// The expression being called.
        callee: ExprId,
        /// The argument expressions, in order.
        args: Vec<ExprId>,
    },
    /// `lhs and rhs` / `lhs or rhs` — a type-algebra logical connective (see
    /// [`LogicOp`]). WORDS, not operators: compile-time type narrowing only
    /// (`crate::narrow`), never lowered to machine code. Synthesizes `Bool`
    /// with `Bool` operands (E0741).
    TypeLogic {
        /// The connective.
        op: LogicOp,
        /// Left operand.
        lhs: ExprId,
        /// Right operand.
        rhs: ExprId,
    },
    /// `not operand` — type-algebra logical negation (the WORD `not`, value
    /// position — locked 2026-06-03). Grammar, not an operator; compile-time
    /// narrowing only, never lowered. Synthesizes `Bool` with a `Bool` operand.
    TypeNeg {
        /// The negated operand.
        operand: ExprId,
    },
    /// `lhs && rhs` / `lhs || rhs` — a value-logical short-circuit connective
    /// (the SYMBOLS `&&` / `||`). These are declared `Operators.ck` operators,
    /// but — alone among operators — carry **no `trait:` witness**: their body
    /// is an inline `if lhs { … } else { … }`, so the resolver desugars them to
    /// this dedicated node rather than a [`Self::MethodCall`]. Short-circuit is
    /// the whole point: exactly the taken branch evaluates `rhs`. Lowers to the
    /// generic `Branch` + merge-block CFG (the same one `match` builds —
    /// `plan_operators.md` §4: "they lower like any `if`"), never a floor leaf
    /// and never a `hir::BinOp`. Synthesizes `Bool` with `Bool` operands
    /// (E0741), identical to the operators it replaces.
    ShortCircuit {
        /// `true` when the `then` (LHS-true) branch evaluates `rhs` and the
        /// eager side is the `false` constant (`&&`); `false` when the `then`
        /// branch is the eager `true` constant and the else branch evaluates
        /// `rhs` (`||`). Read from the operator's `if` body (`Operators.ck`),
        /// never hard-coded.
        then_is_rhs: bool,
        /// Left operand (the short-circuit guard, always evaluated).
        lhs: ExprId,
        /// Right operand (evaluated only on the deciding branch).
        rhs: ExprId,
    },
    /// `value::Type` — the letter-led **coercion** surface (`plan_values_02.md`
    /// §1b) folded onto a general postfix receiver (`(a + b)::usize`, `f()::T`,
    /// `a.b::T`, `xs[i]::T`). The value primaries that carry a coercion inline (a
    /// `Lit`, a `List`) are typed off their own CST child and never lower here;
    /// this node is the *general* value's surface. The written target type is
    /// read off the node's [`SyntaxKind::CoercionExpr`] CST by span — the same
    /// span-keyed reader the literal / list surfaces use — so the checker types
    /// the node at the target (§1.4) and the Floor pass rides the ONE `coerce`
    /// entry (a single `ireduce`/`sextend`/… for a scalar, an identity fold for a
    /// same-repr change). Nothing in the HIR names the target: it stays where the
    /// programmer wrote it, in the source.
    Coerce {
        /// The coerced value (the receiver).
        value: ExprId,
    },
    /// `receiver.field_name` — a field/member read. Carries only the field's
    /// interned name: *which* field it is — a record's own field, a
    /// trait-contributed field under a bound, or unknown (`E0718`) — is the
    /// type stage's job (`TY4c` / `TY6`), not the resolver's. The method-call
    /// form `r.f(...)` is **not** lowered here — it stays a [`Self::Call`]
    /// whose path the method-sugar slice (`TY5`) grows.
    FieldAccess {
        /// The receiver expression (`r` in `r.f`).
        receiver: ExprId,
        /// The accessed field's interned name (`f` in `r.f`).
        field_name: Symbol,
    },
    /// `receiver.method(args…)` — a method-call-sugar node, **not** a field
    /// read (`r.f` with no `()` lowers to [`Self::FieldAccess`]). The resolver
    /// cannot pick the trait, because choosing it needs the receiver's type;
    /// so it lowers the syntactic form here and the method-sugar slice (`TY5`)
    /// walks the node with the receiver's type in hand, rewriting it to the
    /// canonical `Tr::method(receiver, args…)` call (recorded in a side-table,
    /// leaving this node immutable — `TY5` design). The method **name** carries
    /// its own span so the not-found / ambiguous diagnostics (`E0728` / `E0729`)
    /// can underline `.method` rather than the whole call.
    MethodCall {
        /// The receiver expression (`r` in `r.f(…)`).
        receiver: ExprId,
        /// The called method's interned name (`f` in `r.f(…)`).
        method: Symbol,
        /// The source span of the method-name identifier — the diagnostic
        /// target for `E0728` / `E0729`.
        method_span: Span,
        /// The non-receiver argument expressions, in source order.
        args: Vec<ExprId>,
    },
    /// A record-construction literal — `R { f₁: e₁, … }` (named), the
    /// projection-target shell `Q {}` (left of a `with`), or the anonymous
    /// brace `{ f: v }` (right of a `with`, a scope-local tag value that has
    /// no synthesizable type and cannot escape — `docs/impl/type-system/TY6-construction-and-projection.md`).
    /// `ty` carries the resolved base type when a head path is present
    /// (`Resolution::Item(ItemRef::Type)` / `Resolution::Variant`); it is
    /// `None` for the anonymous brace form, which the type stage accepts only
    /// as a `with` operand and otherwise rejects (E0726). Fields are in source
    /// order; *which* field each names, completeness, and value typing are the
    /// type stage's job (`TY6`), not lowering's.
    Record {
        /// The resolved base type, or `None` for the anonymous-record brace.
        ty: Option<Resolution>,
        /// The field initializers, in source order.
        fields: Vec<FieldInit>,
    },
    /// `base with value` — record copy-override (`r with { f: v }`) or
    /// projection (`Q {} with src`). The two forms and the override /
    /// projection / anonymous-source typing rules are routed by the operand
    /// shapes at the type stage (`TY6`); lowering records only the two
    /// operands (`docs/records.md` — Update / Projection).
    With {
        /// The left operand: the override target value, or the projection
        /// target shell (`Q {}`, a [`Self::Record`] with a head `ty`).
        base: ExprId,
        /// The right operand: the override / anonymous-projection brace (a
        /// headless [`Self::Record`]) or the projection source value.
        value: ExprId,
    },
    /// `target with mut value` — the **in-place** form of the single mutation
    /// operator (`docs/syntax.md` · "Mutation: `with` and `with mut`"):
    /// mutates the `uniq` target in place and evaluates to `Unit`. Lowering
    /// records only the two operands; which targets are mutable is a
    /// downstream concern (MA3c-2a lowers the actor-state-field target — a
    /// word store into the actor's state region; `let mut` / `Buffer`
    /// targets stay honest errors until their slices).
    WithMut {
        /// The mutated target (a bare state-field reference this slice).
        target: ExprId,
        /// The replacement value (or patch brace, a headless [`Self::Record`]).
        value: ExprId,
    },
    /// A `[ … ]` list literal (`[1, 2, 3]`, `[]::<Int, 12>`). Carries only the
    /// element expressions; the element-type / size-bound pin
    /// (`::<Int, 12>`) is read off the CST at synth time, exactly as the
    /// numeric-literal and variant-reference turbofishes are — the HIR node
    /// records *what was written*, not the resolved pin. A bare literal's
    /// element type is synthesized from its contents and its size bound from
    /// its length; the empty bare form (`[]`) is a type-stage error (E0713,
    /// nothing to synthesize from).
    List {
        /// The element expressions, in source order.
        elements: Vec<ExprId>,
    },
    /// A `(| … |)` structural `Tuple` literal (`(| 1, "hi", true |)`,
    /// `(| a: e1, b: e2 |)`). Carries only the ordered component value
    /// expressions; component labels are cosmetic (identity is by the ordered
    /// component types, not by label — `docs/types.md`), so they are not
    /// recorded. Lowers by the generic value-type law — a positional
    /// word-sequence over its ordered components, the same law records lower by.
    Tuple {
        /// The component value expressions, in source order.
        components: Vec<ExprId>,
    },
    /// `receiver[index]` — a postfix index-read (slice P2.4). Carries the
    /// receiver (the indexed collection) and the index expression; *which*
    /// collection type it reads and whether the index is in bounds are the
    /// type stage's / runtime's job, not the resolver's. Chained access
    /// (`xs[0][1]`) nests: the inner `Index` is this node's `receiver`.
    Index {
        /// The indexed receiver expression (`xs` in `xs[i]`).
        receiver: ExprId,
        /// The index expression (`i` in `xs[i]`).
        index: ExprId,
    },
    /// A `{ … }` block: zero or more statements then an optional trailing
    /// expression — the block's value (its absence makes the block `Unit`).
    Block {
        /// The block's statements, in order.
        stmts: Vec<Stmt>,
        /// The trailing value expression, if any.
        tail: Option<ExprId>,
    },
    /// `match scrutinee { arm* }` — the closed-set case analysis (`TY7`). The
    /// scrutinee is synthesized in the enclosing scope; each [`Arm`] opens a
    /// fresh scope (its pattern's binders) covering the guard and the body. The
    /// type stage synthesizes the scrutinee, types every arm body, asserts the
    /// match is **exhaustive** over the scrutinee's closed tag set (E0719) and
    /// no arm is unreachable (E0721), and types the match to the union of its
    /// arm bodies.
    Match {
        /// The scrutinee expression.
        scrutinee: ExprId,
        /// The match arms, in source order.
        arms: Vec<Arm>,
    },
    /// `value is Type` / `value is not Type` — a value-position **type test**
    /// (`TY7`). Synthesizes to `Bool`. The asserted type is **not** carried in
    /// the node: the type stage reads it off the CST `TypeTestExpr` node at
    /// this expression's span (the manifest-read discipline a type-assert
    /// pattern and the turbofish reader use), so the node holds only the tested
    /// value and whether the test is negated. The flow-narrowing recognizer
    /// consumes this shape from an `Assert::guard` continuation
    /// (`docs/impl/type-system/TY7-exhaustive-match-and-narrowing.md`).
    TypeTest {
        /// The tested value expression (the left operand).
        value: ExprId,
        /// `true` for the `is not` form — the recognizer narrows to the
        /// residual after removing the type rather than to the type.
        negated: bool,
    },
    /// `while<N> condition { body }` — the bounded iterative loop (MA1.1,
    /// `docs/decisions/decisions-scheduler-model.md` "Loops"): the iterative twin of
    /// `rec<N>`, and — with [`Self::For`] — one of exactly two loop forms.
    /// There is NO unbounded loop in the language: the bound is mandatory
    /// grammar (a bare `while` is the parser's hard E0123), and indefinite
    /// execution is a scheduled actor, never a spin. `bound` CARRIES the
    /// declared maximum iteration count for the lowering pass (MA1.2's CFG
    /// back-edge + the ×N arena-sizing multiplier, `plan.md` §4) — no
    /// runtime bound check is implied by this node. `None` only on a
    /// parser-recovered malformed marker (already diagnosed; fail-soft).
    /// The loop evaluates to `Unit` — iteration is statement-shaped
    /// (`docs/syntax.md` §Loops).
    While {
        /// The declared iteration bound `N` (`None` = parser-recovered).
        bound: Option<u64>,
        /// The loop condition — must synthesize `Bool` (E0732).
        condition: ExprId,
        /// The loop body block.
        body: ExprId,
    },
    /// `for pattern in iterable { body }` — bounded iteration over an
    /// in-hand sequence (`docs/syntax.md` §Loops): bounded by construction,
    /// because every iterable is (a `List<T, N>` carries its bound; a range
    /// carries manifest endpoints). The binder reuses the [`Pattern`]
    /// language primitive — the same rules as a `let` binder, including
    /// irrefutability (E0731) — with each binder's type flowing from the
    /// iterable's element type. Evaluates to `Unit`.
    For {
        /// The loop binder pattern (irrefutable, like a `let`'s).
        pattern: Pattern,
        /// The iterated expression — a `List<T, N>`-typed value or a
        /// [`Self::Range`] (E0733 otherwise).
        iterable: ExprId,
        /// The loop body block.
        body: ExprId,
    },
    /// `start..end` / `start..=end` — a range with manifest integer
    /// endpoints. Deliberately NOT a first-class value type in v0 (MA1.1's
    /// minimal synthesis rule): its one legal position is a [`Self::For`]
    /// iterable, where both endpoints must synthesize `Int` (E0734);
    /// anywhere else it is the hard error E0735. No general Range type
    /// exists to design around.
    Range {
        /// The start endpoint.
        start: ExprId,
        /// The end endpoint.
        end: ExprId,
        /// `true` for the inclusive `..=` form.
        inclusive: bool,
    },
    /// `<Actor>::spawn(args)` — the actor spawn expression. Brings an actor
    /// instance to life; synthesizes to `Actor<T>` (the manifest actor
    /// reference the target names). Carries only the argument expressions: the
    /// target actor path is **manifest-read** off the CST at synth time (the
    /// same discipline [`Self::TypeTest`] and the turbofish reader use), lifted
    /// to `Ty::Actor` and checked against the target's `spawn` slot params
    /// (E0738 on a non-actor target). The `spawn` keyword makes `Foo::spawn`
    /// unrepresentable as a path, so this is its own node rather than a
    /// [`Self::Call`]. Front-end only: a spawn reaching the lowering pass is
    /// the honest `SpawnUnsupported` error (the transport is the next slice).
    Spawn {
        /// The spawn argument expressions, in source order.
        args: Vec<ExprId>,
    },
    /// A surface form not yet lowered. Still spanned, so the projection holds
    /// and nothing is silently dropped; a later slice replaces it.
    Unsupported,
}

/// One `pattern when guard? -> body` arm of a [`ExprKind::Match`]. The
/// pattern's binders are in scope across `guard` and `body`; a guarded arm
/// (`guard.is_some()`) does **not** count toward exhaustive coverage — the
/// guard may fail at runtime — so it can never be the sole arm covering a tag
/// (`docs/impl/type-system/TY7-exhaustive-match-and-narrowing.md`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Arm {
    /// The arm's pattern.
    pub pattern: Pattern,
    /// The optional `when` guard expression (a runtime filter, not a static
    /// guarantee — it never narrows, mirroring soft asserts).
    pub guard: Option<ExprId>,
    /// The arm's body expression.
    pub body: ExprId,
}

/// One lowered match-arm pattern: its [`PatternKind`] and its source [`Span`]
/// (the projection — never absent; the type stage reads the CST node at this
/// span to recover a type-assertion's `: Type` or a variant head's path,
/// exactly as the turbofish and `let`-annotation readers do).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pattern {
    /// The shape of the pattern.
    pub kind: PatternKind,
    /// The source span.
    pub span: Span,
}

/// The shape of a lowered match-arm pattern. Only the forms `TY7` types are
/// distinguished; the asserted type of a [`TypeAssert`](PatternKind::TypeAssert)
/// and the head of a [`Variant`](PatternKind::Variant) are read off the CST at
/// check time (so the HIR carries only the binders the resolver already
/// allocated), matching the manifest-read discipline of the turbofish reader.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PatternKind {
    /// `_` — matches anything, binds nothing (the residual cover).
    Wildcard,
    /// A bare identifier `x` — binds a fresh local and matches anything (the
    /// residual cover, with a binder).
    Binder(LocalId),
    /// `inner : Type` — asserts the scrutinee has the named type and binds
    /// `inner` (when `inner` is a bare identifier) to that type. The asserted
    /// type is lifted from the CST at check time.
    TypeAssert {
        /// The bound local of the inner identifier pattern, if any.
        binder: Option<LocalId>,
    },
    /// A constructor / variant pattern — `Maybe::Some(p)`, `Maybe::None`,
    /// `Cat { name }`. The head path is resolved against the scrutinee's tag
    /// set at check time; the sub-patterns bind their own locals.
    Variant {
        /// The sub-patterns (positional args or field-pattern values), in
        /// source order.
        subpatterns: Vec<Pattern>,
    },
    /// A `[ … ]` list pattern. Lowered structurally; list-pattern
    /// exhaustiveness (Maranget) is a later `TY7` sliver, so the type stage
    /// does not yet derive coverage from it.
    List {
        /// The element patterns, in source order.
        elements: Vec<Pattern>,
    },
    /// A `..rest` element inside a list pattern, optionally capturing the
    /// remainder into `binder`.
    Rest {
        /// The capture binder, if `..rest` (vs. a bare `..`).
        binder: Option<LocalId>,
    },
    /// A literal pattern (`1`, `"x"`, `true`) — matches by value. Coverage
    /// from value patterns is a later sliver.
    Literal,
    /// A parser-recovered or not-yet-lowered pattern shape — binds nothing and
    /// contributes no coverage.
    Other,
}

/// One `name: value` field initializer inside an [`ExprKind::Record`] literal.
/// Carries the interned field name, the name token's own [`Span`] (the
/// diagnostic target when the name is not a field of the constructed type —
/// `E0718`), and the value expression's [`ExprId`]. Not arena-indexed: only
/// expressions carry an id; a field refers to its value by id.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FieldInit {
    /// The field's interned name (`f` in `f: v`).
    pub name: Symbol,
    /// The source span of the field-name identifier — the `E0718` target.
    pub name_span: Span,
    /// The field's value expression.
    pub value: ExprId,
}

/// One statement inside a [`ExprKind::Block`]. Statements are not arena-indexed
/// — only expressions carry an [`ExprId`] and a checker result; a statement
/// refers to its expressions by id.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

/// The shape of a block statement.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum StmtKind {
    /// `let <pattern> = <value>;`. Destructuring is a **language primitive**, not
    /// a match-only feature: the `pattern` here is the same [`Pattern`] type match
    /// arms and (eventually) function parameters bind, so `let x = e`,
    /// `let Point { x, y } = p`, and `let [a, ..rest] = xs` are one uniform rule.
    /// A `let` pattern must be **irrefutable** (the type stage's single-arm
    /// exhaustiveness check, E0731); each binder's type flows from `value`'s type
    /// (a field pattern from the field's declared type, a list element from the
    /// element type). Runtime destructure-to-locals is R2c-cg — a simple
    /// [`PatternKind::Binder`] runs today, a compound pattern type-checks but
    /// lowers to a `None` Floor-IR binder until then.
    Let {
        /// The bound pattern (a simple identifier, `_`, or a destructure).
        pattern: Pattern,
        /// The initializer expression.
        value: ExprId,
        /// `true` for `let mut x = e` — the binder is a mutable (`uniq`) local,
        /// the one legal target of a `with mut` rebind (`docs/syntax.md` ·
        /// "Mutation: `with` and `with mut`"). The type stage reads this to
        /// admit a `with mut` on the binder (else **E0746**); the lowering pass
        /// reads it to bind the local as a REGISTER value threaded through block
        /// params — mutation is ALU, no memory (the register law, owner ruling
        /// 2026-07-18 option b; `ck_lower::mut_lower`). A plain `let` is `false`.
        mutable: bool,
    },
    /// `<expr>;` — an expression evaluated for effect; its value is discarded.
    Expr(ExprId),
    /// `return <expr>?;` — an explicit return. `value` is the returned
    /// expression, or `None` for the bare `return;` shorthand (`return ();` in a
    /// `-> Unit` function). Like a trailing expression, the value is checked
    /// against the enclosing fn's declared `or`-surface
    /// (`docs/impl/type-system/TY8-or-surface-and-panic-payloads.md`); unlike it,
    /// a `return` may appear mid-body and terminates the branch it sits on.
    Return(Option<ExprId>),
    /// `trap (pat) { body }` — a raised-payload handler installed for the
    /// raises that occur after it in the enclosing scope
    /// (`docs/decisions/decisions-error-and-type-model.md` §0 — `trap` is the raise
    /// transport's interception form, the dual of `match` over a returned
    /// `or`-union; the keyword was renamed from `catch` 2026-07-02). The
    /// binder's declared type — a concrete variant, an `or`-union, or the
    /// wildcard `_` / `Error` (the closed existential) — is re-read off the
    /// [`Self`](StmtKind)'s CST span at check time, the manifest-read
    /// discipline the match-arm patterns use; the type stage (`TY8`) binds
    /// `binder` to it and types `body`.
    Trap {
        /// The bound error local — `e` in `trap(e: T)` / `trap(e: _)`, or
        /// `None` for the binder-less catch-all `trap(_)`.
        binder: Option<LocalId>,
        /// The handler body block expression.
        body: ExprId,
    },
    /// `defer <expr>;` — registers `expr` to run when the enclosing scope
    /// exits, on **both** exit paths: the normal tail (appended in reverse
    /// registration order) and the raise-propagation path (LC10,
    /// `docs/decisions/decisions-error-and-type-model.md` §0). The expression is evaluated
    /// for effect; its value is discarded.
    Defer(ExprId),
}

/// One lowered body — a function body or a `const` initializer. Expressions
/// live in a flat arena indexed by [`ExprId`]; `root` is the top expression.
/// Per-expression results (types, in `ck_types`) are kept in side-tables keyed
/// by [`ExprId`], leaving this tree immutable after lowering.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Body {
    exprs: Vec<Expr>,
    root: ExprId,
}

impl Body {
    /// The expression node behind an [`ExprId`].
    ///
    /// # Panics
    /// Panics if `id` was not allocated for this body.
    #[must_use]
    pub fn expr(&self, id: ExprId) -> &Expr {
        &self.exprs[id.0 as usize]
    }

    /// The body's top (root) expression.
    #[must_use]
    pub const fn root(&self) -> ExprId {
        self.root
    }

    /// Every expression node in allocation order — for walking the whole body
    /// and for asserting the projection (every node carries a real span).
    pub fn iter(&self) -> impl Iterator<Item = &Expr> {
        self.exprs.iter()
    }
}

/// Builds a [`Body`]'s expression arena during lowering: allocate child nodes
/// first, then their parent, then [`finish`](BodyBuilder::finish) with the root.
#[derive(Debug, Default)]
pub struct BodyBuilder {
    exprs: Vec<Expr>,
}

impl BodyBuilder {
    /// A fresh, empty builder.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Allocate an expression node, returning its [`ExprId`].
    ///
    /// # Panics
    /// Panics if the expression id space is exhausted (more than `u32::MAX`).
    #[must_use]
    pub fn alloc(&mut self, kind: ExprKind, span: Span) -> ExprId {
        let id = ExprId(
            u32::try_from(self.exprs.len()).expect("ck_hir: ExprId space exhausted (> u32::MAX)"),
        );
        self.exprs.push(Expr { kind, span });
        id
    }

    /// Finish the body with `root` as its top expression.
    #[must_use]
    pub fn finish(self, root: ExprId) -> Body {
        Body {
            exprs: self.exprs,
            root,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ck_span::{BytePos, FileId};

    fn span(start: u32, end: u32) -> Span {
        Span::new(FileId(0), BytePos(start), BytePos(end))
    }

    #[test]
    fn body_builder_allocates_spanned_nodes_and_round_trips() {
        // Build `f(1)`: a literal arg, a callee ref, then the call over them.
        let mut b = BodyBuilder::new();
        let arg = b.alloc(ExprKind::Lit(Lit::Int), span(2, 3));
        let callee = b.alloc(ExprKind::Ref(Resolution::Local(LocalId(0))), span(0, 1));
        let call = b.alloc(
            ExprKind::Call {
                callee,
                args: vec![arg],
            },
            span(0, 4),
        );
        let body = b.finish(call);

        assert_eq!(body.root(), call);
        assert_eq!(body.expr(arg).span, span(2, 3));
        let ExprKind::Call { callee: c, args } = &body.expr(call).kind else {
            panic!("root should be a call");
        };
        assert_eq!((*c, args.as_slice()), (callee, [arg].as_slice()));
        // Projection: every allocated node carries a real (non-empty) span.
        assert_eq!(body.iter().count(), 3);
        assert!(body.iter().all(|e| e.span.start < e.span.end));
    }
}
