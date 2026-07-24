# CkLang

## The goal of the language

CkLang is not a niche tool bolted to one problem. The bet is a single language
that spans the whole stack — low-level systems code over raw memory and
syscalls, the actor runtime that hosts it, native and GPU-bound rendering, and a
first-class machine-learning library — without changing paradigm as you descend.
One surface, one runtime discipline, from the ISA leaf up to a tensor kernel.

The pitch, verbatim from `README.md`:

> **A programming language for the AI authoring era.**
>
> CkLang writes like a 2024 type-driven language, runs like a 1972 Smalltalk
> image with the speed of 2010 Rust, and observes itself like a debugger from a
> decade we haven't reached yet. The synthesis is the design — none of those
> properties is the goal alone, and none of them is sacrificed for the others.

And the synthesis in one paragraph (again `README.md`):

> A small set of 1960s/70s disciplines — Algol block structure, Pascal manifest
> typing, ML closed sums, Hewitt actors, Erlang isolation, Cyclone regions,
> Smalltalk introspection — assembled with modern surface ergonomics (closed
> sums + pattern matching, monomorphized generics, structured errors, effect
> rows) and an AI-first commitment that treats *every type as authorial context*
> and *every observable event as feedback*. The result is a language whose
> runtime is small enough to hold in your head, whose execution is direct enough
> to lower nearly 1-to-1 to machine code, and whose surface is rich enough that
> an AI author has everything it needs from the source alone.

Every modern convenience earns its place by lowering simply: manifest typing so
lowering is decidable per node with no inference engine; closed sums so a tag
test is a set lookup, not a subtype lattice; bounded collections so an arena is
sized at compile time; monomorphized generics so a call is a direct call with no
vtable; no GC because each actor owns an arena freed at stop. The language
*refuses* any feature whose runtime cost the tiny floor cannot absorb — that
refusal is the design constraint, and the breadth (systems, actors, rendering,
GPU, ML) falls out of it. `ck edit`, the editor, is itself a CkLang program:
turtles all the way down. You write modern, it runs 1960s, it observes 2030s.

## The intellectual lineage — Douglas T. Ross, and OOP corrected

CkLang's shape is a deliberate return to ideas the mainstream took and then
mis-built. Two the owner traces to Douglas T. Ross are implemented here on
purpose:

- **The plex.** A record — an actor's state, a message, a tuple — is a *value
  with a computed size*: a bounded POD whose layout and byte-extent are known at
  compile time (`CLAUDE.md` names actor state "a *plex*, in Douglas T. Ross's
  sense"). There is no boxed object with a header and a hidden vtable pointer;
  there is a plex, and its size is arithmetic over its fields. Every value type —
  `String`, `Color`, `Money`, a `record`, the actor itself — is a plex under one
  law; nothing is special.
- **The discriminated union.** CkLang's closed or-unions (`data` is sugar over
  records + `or`) are tagged sums: a variant is a tag plus at most one payload,
  membership is a set lookup, and a `match` is exhaustive over a closed set.
  Naming data by its shape — not by an open inheritance hierarchy — is the
  discipline the design keeps.

From these follows the stance the language is an experiment in: **no vtables and
no virtual calls anywhere.** All dispatch is static — monomorphized generics plus
the trait coherence law, where `Trait<T, …>::…` resolves to a concrete function
at compile time (no dictionary, no method table). Indirection is not scattered
through the object graph as it is in class-based OOP; it is reduced to exactly
**one explicit place** — the actor boundary, where a message crosses through a
bounded ring and dispatch happens on a static tag. Late binding exists, but it is
visible, singular, and bounded, not ambient.

This is a correction of what OOP got wrong: implicit indirection (every call
potentially virtual), open inheritance (behavior grafted from a distance), and
ambient mutable objects (identity and state fused, reachable from anywhere).
CkLang replaces them with explicit data (plexes and closed sums), static dispatch
(direct calls the compiler resolves), and one visible boundary for the only late
binding it keeps.

## Status and scope

This document is a formal description of the CkLang surface evidenced by
`tests/corpus/stdlib`. The corpus is executable language material, not a
collection of parser examples. The grammar below describes the constructs
used there and the semantic laws those files rely on.

The description has two scopes:

- **Normative core:** syntax and semantics directly demonstrated by the
  standard-library source and headers.
- **Referenced runtime surface:** actors, effects, and tests are named by the
  standard-library contracts; their governing designs are specified elsewhere
  (the actor model in `plan_actor_state.md`). They are identified here without
  inventing a second grammar for them.

The grammar is EBNF-like. `;` terminates a declaration or statement where the
production shows it. Whitespace and comments are lexical trivia.

```mermaid
flowchart TD
  Source[".ck / .ckh source"] --> Lex[Lexer]
  Lex --> Parse[Parser]
  Parse --> Resolve[Name and type resolution]
  Resolve --> Traits[Trait and operator coherence]
  Traits --> Lower[Lowering]
  Lower --> Floor["CkLang stdlib + closed Floor"]
  Floor --> Binary["Native binary / runtime"]
```

## Lexical model

Identifiers are Unicode names beginning with an identifier character and
continuing with identifier characters. The corpus uses PascalCase for module
and type names and lower-case names for functions, fields, and locals.
Identifiers are case-sensitive.

The following punctuation has one primary role each:

| Form | Meaning |
|---|---|
| `::` | module/type path, associated item, or value specialization/coercion |
| `.` | runtime value member projection |
| `<>` | generic arguments in type position; specialization after `::` |
| `[]` | indexing and list syntax |
| `..` | range/spread syntax |
| `;` | statement terminator |
| `=>` | lambda body arrow |
| `->` | function, trait, or match-arm result arrow |
| `=` | initializer or declaration body separator; never local reassignment |
| `with mut` | mutation |

`::` is deliberately two-surfaced in value position:

```ck
Floor::load::<u8>(at)       // path call plus specialization
42::u8                      // coercion to the named target type
```

After a value's `::`, `<` starts specialization (`x::<T>`); a letter starts
coercion (`x::T`). A coercion names the complete target type. There is no
numeric literal suffix such as `42_u8`.

Comments begin with `//` and continue to the end of the line. Public headers
also use a triple-quoted prose block immediately after the module declaration
and documentation comments beginning with `///`.

## Lexical literals

The core literal forms used by the corpus are:

```ebnf
IntLiteral       = decimal digits | hexadecimal literal ;
FloatLiteral     = digits, ".", digits ;
BoolLiteral      = "true" | "false" ;
CharLiteral      = "'", character, "'" ;
StringLiteral    = '"', { character | escape }, '"' ;
PatternLiteral   = "`", pattern source, "`" ;
ListLiteral      = "[", [ Expr, { ",", Expr } ], "]" ;
TupleLiteral     = "(|", [ Expr, { ",", Expr } ], "|)" ;
```

String literals are byte-oriented values. Escapes are used for control bytes
such as `\r`, `\n`, and `\0`. A string is not a compiler-special reference
type: it is a bounded value type whose representation is described below.

The literal claim system extends lexical syntax through CkLang declarations.
It is a bounded regular language only: it has no recursion, nesting,
backtracking, whole-lexeme alternation, or unbounded `*` repetition. Its
forms are:

```ebnf
Pattern        = Class | QuotedChar | Sequence | CharAlternation
               | Repeat | Optional | OneOrMore | Capture | SeparatedRun
               | PatternName ;
Class          = "digit" | "hex" | "alpha" | "alnum" | "sign" | "ws" ;
QuotedChar     = "'", character, "'" ;
Sequence       = Pattern, { Pattern } ;
CharAlternation= QuotedChar, "|", QuotedChar, { "|", QuotedChar } ;
Repeat         = Pattern, "{", integer, [ ",", integer ], "}" ;
Optional       = Pattern, "?" ;
OneOrMore      = Pattern, "+" ;
Capture        = "<", identifier, ":", Pattern, ">", [ "?" ] ;
SeparatedRun   = Pattern, "+", "sep", QuotedChar ;
```

`Literal<T>` claims associate markers, a pattern, and a constant fold
`from_literal` function with a type. Capture shapes are synthesized from the
pattern: digit and hex runs become `Int`, decimal shapes become `Float`, a
single character becomes `Char`, alphabetic runs become bounded `String<N>`,
and an optional capture becomes `Option<T>`.

## Compilation units

One source file declares one module. The module name follows the file name.
Implementation files use `.ck`; public header files use `.ckh`.

```ebnf
Module         = "mod", TypeName, { Item } ;
Header         = "mod", TypeName, [ Prose ], { PublicItem } ;
Prose          = '"""', { character }, '"""' ;
PublicItem     = TypeAlias | Newtype | Record | Data | Trait | Effect
               | FunctionSignature | Const ;
```

The public header contains bodyless declarations. The implementation file
contains their bodies. A module path is written with `::`:

```ck
mod Bytes
fn str_len(s: String) -> Int = s.value.len::Int

Bytes::str_len(value)
```

An item is one of a type declaration, value declaration, trait, effect,
operator, implementation, or function:

```ebnf
Item = TypeAlias | Newtype | Record | Data | Trait | Effect
     | Operator | Impl | Const | Function ;
TypeAlias        = "type", TypeName, [ GenericParams ], "=", Type ;
Newtype          = "newtype", TypeName, [ GenericParams ],
                   ( "=", Type | "{", { FieldDecl | TypeMetadata }, "}" ),
                   [ "composes", TypeList ] ;
TypeMetadata     = identifier, ":", ( integer | BoolLiteral ), [ "," ] ;
Const            = "const", identifier, [ ":", Type ], "=", Expr, ";" ;
FunctionSignature= "fn", identifier, GenericParams, "(",
                   [ Parameters ], ")", "->", Type ;
TypeName         = identifier ;
GenericArgs      = [ "<", Type, { ",", Type }, ">" ] ;
PathPrefix        = identifier, "::", { identifier, "::" } ;
```

Visibility is determined by the header/implementation split and module
resolution. The standard library uses headers for public surfaces and keeps
helpers in `.ck` implementations.

## Types

### Type grammar

```ebnf
Type             = TypePath | TypeApplication | TupleType | FunctionType
                 | UnionType | WildcardType ;
TypePath         = [ PathPrefix ], TypeName ;
TypeApplication  = TypePath, "<", Type, { ",", Type }, ">" ;
TupleType        = "(|", [ FieldType, { ",", FieldType } ], "|)" ;
FieldType        = [ identifier, ":" ], Type ;
FunctionType     = "fn", "(", [ TypeList ], ")", "->", Type ;
UnionType        = Type, "or", Type ;
TypeList         = Type, { ",", Type } ;
```

`or` forms a union type. It is also a type-algebra predicate connective in
constraints; symbolic `||` is the value-level Boolean operator.

Tuples have three distinct forms, never interchanged: `Tuple<u8, usize>` is
the unnamed, positional, heterogeneous tuple *type*; `(| position: u8, size:
usize |)` in type position is the *named* tuple type — record-like (components
addressed by name) but sealed, so unlike a `record` it can never be used in a
trait; and `(| 2, 3, 4 |)` in expression position is the tuple *literal*,
whose type is the unnamed `Tuple<u8, u8, u8>`.

### Aliases and value types

An alias is transparent and introduces no new type identity:

```ck
type Int = i64
type Float = f64
type Size = u16
type usize = u64
```

A `newtype` introduces a distinct nominal type with an explicit
representation. Its constructor and representation projections follow the
generic value-type law; no type name is special to the compiler.

```ck
newtype String<size: Size> = (| position: usize, len: usize |)
type String = String<64>
newtype Color = u32
```

The same law covers scalar newtypes, tuple newtypes, and records. The
standard-library `String` is a bounded two-word descriptor: an offset into an
actor-owned region and a byte length. `String<N>` carries a capacity bound;
the bare `String` alias selects the default bound.

Records are named products:

```ebnf
Record         = "record", TypeName, [ GenericParams ],
                 [ "composes", TypeList ], "{", { FieldDecl }, "}" ;
FieldDecl      = identifier, ":", Type, [ "," ] ;
```

Construction and projection are ordinary value operations:

```ck
record Region { offset: usize, size: usize }
let r = Region { offset: base, size: bytes };
let n = r.size;
```

Data declarations are closed tagged unions. Variants may have no payload or
one payload:

```ebnf
Data           = "data", TypeName, [ GenericParams ],
                 [ "composes", TypeList ], "{", VariantList, "}" ;
VariantList    = Variant, { Variant, [ "," ] } ;
Variant        = TypeName | TypeName, "(", Type, ")" ;
```

```ck
data Option<T> { None, Some(T) }
data ClockMisuse composes Error { UnknownEntry, ZeroInterval }
```

There is no built-in `Result` wrapper in the corpus model. Accountable errors
are ordinary data returned in a union; catastrophic failures are raised.

### Primitive and floor types

The floor declares the scalar types `i8`, `i16`, `i32`, `i64`, `u8`, `u16`,
`u32`, `u64`, `f8`, `f16`, `f32`, `f64`, `Bool`, `bit`, `byte`, and `Char`.
It also declares `usize` (the pointer/offset width), `Region`, `Address`, and
`TickHandle`.

`Region` is an offset/size fence: an `(offset, size)` pair. Offsets are not
addresses. `Address` is the one absolute address — a region base plus a byte
offset — produced by `Floor::address_at` and consumed by a typed load or
store. `TickHandle` is the opaque one-word receipt returned by `Floor::tick`.
A value crossing a function boundary is kept to the supported ABI width;
stdlib parsers therefore write wide results into caller-owned regions rather
than returning arbitrary-width records.

Every collection carries a compile-time maximum:

```ck
newtype List<T, size: Size>
newtype Map<K, V, size: Size>
newtype Set<T, size: Size>
newtype Pattern = String<256>
```

The bound is part of the type. Runtime lengths must not exceed it. This
bounded-everything rule also applies to loops, recursion, mailboxes, timer
tables, and region allocation.

## Declarations

### Functions

```ebnf
Function        = "fn", [ "rec", "<", IntLiteral, ">" ], identifier,
                  GenericParams, "(", [ Parameters ], ")",
                  "->", Type, [ EffectRow ], FunctionBody ;
Parameters      = Parameter, { ",", Parameter } ;
Parameter       = identifier, ":", Type ;
FunctionBody    = Block | "=", Expr ;
```

Function parameters are manifestly typed. Functions have one signature: no
optional parameters, default arguments, or ordinary overloads. An effect
declaration is the narrow exception and may declare same-name operations with
different parameter shapes.

The declared return type is checked against the block's trailing expression.
An absent trailing expression returns `Unit`. `Nothing` is compatible with
any result because it never returns.

The `rec<N>` marker declares the maximum recursion depth for a recursive
function. Recursion without an explicit bound is invalid; a bound on a
non-recursive function is also invalid.

### Generic constraints

```ebnf
GenericParams    = [ "<", GenericParam, { ",", GenericParam }, ">" ] ;
GenericParam     = identifier, [ ":", Type ], [ Constraint ] ;
Constraint       = "where", ConstraintExpr ;
ConstraintExpr   = identifier, "is", Type, { "or", Type }
                 | ConstraintExpr, "and", ConstraintExpr ;
```

The corpus uses explicit finite constraints to close the floor's scalar
surface:

```ck
fn iadd<T>(a: T, b: T) -> T
  where T is i8 or i16 or i32 or i64 or u8 or byte or u16 or u32 or u64
```

`is`, `is not`, `and`, `or`, and `not` in type predicates are distinct from
value operators. Constraints select a legal type; they do not inspect a
runtime tag.

### Traits and implementations

```ebnf
Trait            = "trait", TypeName, GenericParams,
                   [ "composes", TypeList ], "{", { TraitMember }, "}" ;
TraitMember      = FieldDecl | FunctionSignature | ConstDecl ;
ConstDecl        = "const", identifier, [ ":", Type ] ;
Impl             = "impl", TypePath, GenericArgs, [ "where", ConstraintExpr ],
                   "{", { Function | ConstDecl }, "}" ;
```

Traits provide behavior and may contribute fields. Implementations are
selected by their declared type arguments. There is one implementation for a
coherent input key; for binary operations that key is the operand pair
`[A, B]`, and the result `R` is determined by that pair.

```ck
trait Add<A, B, R> { fn add(a: A, b: B) -> R }
trait Sub<A, B, R> { fn sub(a: A, b: B) -> R }
impl Sub<Time, Time, TimeSpan> {
  fn sub(a: Time, b: Time) -> TimeSpan = TimeSpan(a.value - b.value)
}
```

The syntax is `impl Trait<...>`, not `impl Type for Trait`. Cross-type
conversion is explicit through a `Convert<T, U>` implementation; it is not
implicit coercion.

### Effects

```ebnf
Effect           = "effect", TypeName, GenericParams,
                   "{", { FunctionSignature }, "}" ;
EffectRow        = "effect", TypeList ;
```

An effect is a capability contract. A function that uses capabilities lists
them in its effect row. `Panic` is declared as an effect contract, but its
raise operation is compiler-lowered rather than provider-dispatched. Provider
resolution and actor-facing effect wiring are outside this stdlib-only
grammar.

### Operators

Operators are language declarations, not compiler-built-in symbols:

```ebnf
Operator         = "operator", ( "prefix" | "infix" ), OperatorSymbol,
                   "{", "precedence", ":", integer, ",",
                   [ "trait", ":", TypePath, ], "}",
                   "(", Parameters, ")", "->", Type, "=", Expr ;
```

The live operator table declares:

| Precedence | Operators | Dispatch |
|---:|---|---|
| 11 | `-`, `~`, `!` prefix | `Neg`, `BitNot`, `Not` |
| 10 | `*`, `/`, `%` | `Mul`, `Div`, `Rem` |
| 9 | `+`, `-` | `Add`, `Sub` |
| 8 | `++` | `Concat` |
| 7 | `<<`, `>>` | `Shl`, `Shr` |
| 6 | `<`, `<=`, `>`, `>=` | `Ord` |
| 5 | `==`, `!=` | `Equals` |
| 4, 3, 2 | `&`, `^`, `\|` | `BitAnd`, `BitXor`, `BitOr` |
| 1, 0 | `&&`, `\|\|` | inline short-circuit bodies |

Higher precedence binds more tightly. Operators do not declare associativity;
same-precedence chains require explicit parentheses. `+` is numeric only;
`++` is concatenation; `^` is bitwise XOR, never exponentiation.

## Statements and expressions

### Blocks and statements

```ebnf
Block            = "{", { Statement }, [ Expr ], "}" ;
Statement        = LetStmt | ExprStmt | ReturnStmt | DeferStmt
                 | CatchStmt | ForStmt | WhileStmt ;
LetStmt          = "let", [ "mut" ], Pattern, [ ":", Type ], "=", Expr, ";" ;
ExprStmt         = Expr, ";" ;
ReturnStmt       = "return", [ Expr ], ";" ;
DeferStmt        = "defer", Expr, ";" ;
CatchStmt        = "catch", "(", Pattern, ")", Block ;
ForStmt          = "for", Pattern, "in", Expr, Block ;
WhileStmt        = "while", "<", IntLiteral, ">", Expr, Block ;
```

The final expression of a block is its value and has no semicolon. Newlines
are not statement terminators. There is no bare assignment statement and no
`assert` keyword.

Bindings are introduced by `let`. A `let mut` binding permits `with mut`.
Mutation has exactly two forms:

```ck
let copy = value with { field: replacement };
let mut n: Int = 0;
buffer with mut { len: buffer.len + 1 };
```

`with` returns a copied value. `with mut` updates a live mutable value and
returns `Unit`; its bare-expression form replaces the whole value.

`defer` runs on both normal and raised exits. `catch` handles an explicit
raise in the calling stack. `return` exits the current function; bare `return`
is only valid for `Unit`.

### Bounded iteration

`for` iterates a bounded list or a manifest integer range. Ranges are not
first-class values:

```ck
for x in values { consume(x); }
for i in 0..10 { consume(i); }
```

`while<N>` repeats while its Boolean condition holds, for at most `N`
iterations. Starting iteration `N + 1` raises `IterationBound::Exceeded`.
There is no unbounded `while`, `loop`, or `do-while`. Recurring, indefinite
work is not a loop at all: it belongs to the one sanctioned non-1:1 grain, the
recurring tick (`Floor::tick`), which registers a handler to fire every
interval — the single unboundedness the surface deliberately cannot spell.

### Expression grammar

```ebnf
Expr             = Literal | PathExpr | Call | Constructor | RecordValue
                 | ListLiteral | TupleLiteral | Lambda | Match
                 | IfExpr | WithExpr | Unary | Binary | Index | Projection
                 | Parenthesized ;
PathExpr         = [ PathPrefix ], identifier ;
Arguments        = Expr, { ",", Expr } ;
Constructor      = TypePath, "(", [ Arguments ], ")" ;
RecordValue      = TypePath, "{", { identifier, ":", Expr, [ "," ] }, "}" ;
Parenthesized    = "(", Expr, ")" ;
Literal          = IntLiteral | FloatLiteral | BoolLiteral | CharLiteral
                 | StringLiteral | ListLiteral | TupleLiteral ;
Call             = Expr, "(", [ Arguments ], ")" ;
Projection       = Expr, ".", identifier ;
Index            = Expr, "[", Expr, "]" ;
Unary             = OperatorSymbol, Expr ;
Binary            = Expr, OperatorSymbol, Expr ;
Lambda           = "(", [ Parameters ], ")", "=>", ( Expr | Block ) ;
Match            = "match", Expr, "{", { PatternArm }, "}" ;
PatternArm       = Pattern, [ "when", Expr ], "->", Expr ;
BlockFields      = "{", identifier, ":", Expr, { ",", identifier, ":", Expr }, "}" ;
WithExpr         = Expr, "with", [ "mut" ], ( BlockFields | Expr ) ;
```

The value `.` projection and type/module `::` path are not interchangeable.
Method syntax is sugar for a trait-root call with the receiver as its first
argument. A function value is referenced with its `::` root path.

### Patterns and matching

```ebnf
Pattern          = IdentifierPattern | "_" | ConstructorPattern
                 | RecordPattern | ListPattern | TuplePattern
                 | LiteralPattern | TypedPattern ;
ListPattern      = "[", [ Pattern, { ",", Pattern } ], "]" ;
SpreadPattern    = "..", Pattern ;
```

Patterns destructure closed data, records, tuples, and bounded lists. `..`
means "the remainder" in list patterns and "unmatched fields" in record
patterns. A `when` guard is Boolean and observation-free; a false guard lets
matching continue.

The corpus uses `match` as the conditional expression:

```ck
match condition {
  true  -> first_case()
  false -> second_case()
}
```

All arms produce a compatible result. A raised `Panic::raise` is divergent and
can satisfy any result type.

### Boolean and type algebra

Value Boolean operators are `&&`, `||`, and `!`. `&&` and `||` short-circuit.
Their operands and result are `Bool`.

Type predicates use words: `is`, `is not`, `and`, `or`, and `not`. A type
predicate and a value Boolean operator cannot be mixed into one algebraic
expression. Write sequential guards when both type narrowing and value
checking are required.

## Effects — capabilities named in the signature

The `effect` grammar is given under [Declarations](#effects); this section is
its rationale and use. An effect is a named bundle of side-effecting operations,
and a function must list in its `effect` row every effect it incurs **directly** —
file I/O, network, time, logging, allocation context. There is no umbrella `Io`:
a function that reads a file and opens a socket writes `effect File, Net`, and
calling `Net::send` without `Net` in the row is a compile error (`E0413`).

**Why they exist.** For an AI author — and any reader — the signature must carry
the truth: every side channel a function can reach is visible without opening the
body. No ambient I/O, no hidden global writer, no surprise syscall. The row is
also the capability manifest the runtime wires to providers, and — because
effects are the language's capability boundary — the surface a supply-chain check
bounds (effect names are project-globally unique, `E0501`).

**Rows are local and exact.** A written row names exactly the effects the body
performs *directly*; effects reaching it through a called function are
**inferred** by the effect graph and never restated (`docs/effect-rows.md`,
locked 2026-05-27). `fn greet(…) effect Log { Log::info(…) }` declares `Log`
because it calls the operation; a caller `fn run() { greet(…) }` writes no row for
`Log` — it calls a function, not an operation, and the graph propagates the need.
Under-declaring is `E0413`; over-declaring is the twin error. This is
deliberately the *opposite* of function coloring (C#'s `async`, Haskell's `IO`):
the contagious annotation is unwritable because a row may name only direct
effects, and the **actor** is the boundary that discharges the effect — so
nothing has to thread it up to `main`.

**Writing your own.** Declare an `effect` with its operation signatures and a
mandatory `test { … }` mock block; the compiler refuses one without the mock,
because the mock is part of the contract:

```ck
effect Log {
  fn info(line: String) -> Unit

  test {
    state { entries: List<LogLine> = List::new() }
    fn info(line: String) -> Unit { /* append the line to entries */ }
  }
}
```

An implementation is a **provider**: `mod StdoutLog provides Log` for a stateless
one, or `actor RuntimeMeta provides Meta` when the provider needs its own state,
mailbox, or message ordering. Contract operations are rowless (the capability
*is* the effect); a provider's functions carry the lower effect rows they
compose, and a composed effect bounds them with a `permits` budget. Resolution is
never silent — one implementation is used directly, several force an explicit
`config.{env}.ck` choice, zero is an error. Tests need no wiring: a test names the
effect (or a specific provider) as a parameter and gets the mock automatically.

## Dependency injection — a compile-time capability graph

CkLang has dependency injection, but not the kind that ships with a container and
a reflection engine. The DI mechanism *is* the effect system: an effect is a
service interface, a `mod`/`actor … provides Effect` is an implementation, and
the compiler binds one to the other **at compile time** (`docs/traits.md`:
"effects are the language's mechanism for module-level service injection … the
compile-time DI graph binds a provider").

**How a dependency is provided.** Code depends on a capability by naming the
effect in its row (`effect Db`, `effect Clock`), never by importing a concrete
type or asking a container for one. The binding is resolved by the rules in
[Effects](#effects--capabilities-named-in-the-signature): a single
`… provides Effect` in the build is used directly; several force an explicit
per-environment choice in `config.{env}.ck` (`Log <- FileLog`); zero is a compile
error. There are no silent defaults — resolution is forced, explicit, or
rejected, so within one environment an effect name means exactly one
implementation everywhere. That `config.ck` wiring turns DI into a compile-time
capability graph rather than a runtime reflection nightmare (`docs/pitch.md`).

**How it differs from container/reflection DI.** In a mainstream framework
(Spring, Guice, .NET's built-in service provider) a container holds a registry of
bindings and, at run time, a reflective lookup resolves a requested type — an
indirection that can fail late, be reconfigured dynamically, and stays invisible
in the type. CkLang has none of that:

- **No container and no registry object.** The binding is edges in the compiler's
  effect graph, discharged during compilation (the provider tree-search and the
  config tie-break run in the driver before codegen).
- **No reflection and no annotations.** Nothing is resolved by scanning types at
  run time; there is no injector to configure.
- **No hidden indirection.** The dependency is the effect row on the signature —
  visible, local, and exact — and it bottoms out either at the actor boundary
  (where the graph wires the provider) or at a directly-named provider. A missing
  or ambiguous binding is a compile error, not a run-time exception.

**How it ties into testing and mocking.** The same DI machinery wires test mocks —
the test framework is a *consumer* of the language's DI, not a parallel
implementation (`docs/compiler-level-testing.md`). A `test fn` requests a
dependency by naming it in its parameter list, and the compiler injects a fresh
instance: a bare effect name (`(l: Log)`) yields the effect's bundled `test { }`
mock, a provider name (`(n: FlakyNet)`) yields that specific provider, and — in a
compiler-level test — a compiler artifact (`(ast: Ast)`, `(meta: MetaStream)`)
yields that stage's value. The parameter list *is* the DI surface: no attributes,
no naming convention, no setup call. Because the mock is a mandatory part of every
effect's contract and a mocked effect needs no production provider to resolve
under test, effectful code is injectable-and-mockable by construction — DI and the
mock contract are the same mechanism seen from two sides.

## Memory and effects of execution

CkLang has no ambient heap, garbage collector, free-list, or hidden mutable

CkLang has no ambient heap, garbage collector, free-list, or hidden mutable
global. The stdlib reserves a fixed region and composes it with offset
arithmetic:

1. `Floor::mmap` obtains raw storage.
2. `Alloc::os_acquire` pairs the base with its known size as a `Region`.
3. `Alloc::slice` creates fenced subregions without a syscall.
4. `Floor::address_at` computes a temporary `Address` from a region and offset.
5. `Floor::load` and `Floor::store` access typed values.
6. `Alloc::os_release` returns the whole region.

Scratch allocation is bump allocation into an arena. A dispatch resets its
cursor; there is no per-object `free`. Bounds are compile-time obligations
with defensive raises for violations.

### The actor boundary

The only mutable persistent program state is an actor's state. An actor is a
runtime boundary — a unit of deployment — and nothing more; its complete model
is `plan_actor_state.md`. Inside the boundary, functions are just functions and
state is just state, so the surface is the same surface described above. The
boundary adds one thing only: how messages cross it.

- **State is actor-scope `let mut`.** An actor's persistent state is its
  actor-scope `let mut` bindings — any name, any number, any type (a `record`
  or a bare scalar). There is no `state` keyword and no privileged name. One
  rule governs a `let mut` in either scope: it lives in the allocation of its
  lexical scope. A fn-scope binding rides a register or frame; an actor-scope
  binding — visible to every fn in the actor and persisting across dispatches
  — is always a slot in the actor's region.
- **The actor is sugar for a record plus trait impls.** `actor Foo { … }`
  expands source-to-source to a `record Foo` (its bindings become fields, plus
  an `id` header and a `mailbox` field) together with a network of impls:
  a user `impl ActorSpawn<Foo>` (the `spawn` initializer), one
  `impl Receive<Foo, M>` per `receive<M>`, a per-actor `FooOps` trait for the
  actor's helpers, and a compiler-generated `impl Actor<Foo>` supplying `start`
  and `stop`. There is no `self` and no ambient cell: a helper or handler that
  touches state takes the region as an ordinary receiver-first parameter
  `c: T`, by the same trait dispatch every trait method uses.
- **The region is the actor record.** Record parameters cross by reference —
  the receiver *is* the region. The actor's region is sized by the ordinary
  record fold over `id`, its bindings, the mailbox, and its arena; there is no
  actor-special `sizeof` and no hidden windows. One `Alloc::os_acquire` at
  spawn reserves the whole region; one `Alloc::os_release` at stop reclaims it.
- **A reference is an id, nothing more.** Spawning returns
  `ActorRef<T> = { id }` — a POD value, phantom-typed on `T`. It is not a
  mailbox and not a region pointer (either would dangle when the supervisor
  respawns a crashed instance under the same id); the id is the one durable
  field, and everything else resolves fresh from the registry.
- **Messages cross by type; delivery is enqueue, dispatch is the tick.**
  Message types are declared outside the actor so both sides agree on their
  size. `Supervisor::send::<T, M>(id, m)` is the id-addressed enqueue
  primitive; `Target::send::<M>(m)` is round-robin sugar over it, and
  `h.send::<M>(m)` / `h.stop()` are handle sugar. A send copies the message
  into the next free block of that instance's mailbox ring — cycling the write
  offset (never *bumping*, which means allocating), over-writing a reused
  block, never freeing — and returns immediately; a full ring plus another send
  crashes the system. Dispatch is decoupled: on a `Floor::tick` the mailbox
  dequeues a block, reads the static `M`-tag, and directly calls
  `Receive::receive(region, msg)` — a static call, never a vtable or
  `CallIndirect`. A mailbox is one bounded `Ring` per receiver
  (`concurrency(R) × block_size(R)`), and is itself a field of the actor
  region.
- **The Supervisor is the registry and router.** It maps each actor type to
  its live instances; that registry is itself the Supervisor's own actor-scope
  `let mut`, so routing is an ordinary fn over a binding — no special
  machinery.
- **Ending is three explicit hard kills.** An actor stops in exactly one way —
  halt, do not drain the mailbox, deregister, free the one region — with three
  callers: itself via `stop()`, its spawner via `h.stop()`, and the supervisor
  by id. There is no idle or transient stop. The program exits when the
  Supervisor's registry empties — nothing left to run, so it calls `os_exit`;
  there is no quiescence detection.

## Why actors have a mailbox — rings and Wayward

The [actor boundary](#the-actor-boundary) already states the law: send is an
enqueue, dispatch is the tick drain. This section is the *why* and the pieces
that realize it.

An actor has a mailbox because the boundary must be the one place indirection
lives, and it must be **bounded and calculable**. Send and receive never
rendezvous: a send copies the message into the next free block of the target
instance's ring and returns immediately; later, on a `Floor::tick`, the drain
dequeues a block and makes a *static* call to the handler. Decoupling them
through a fixed ring is what buys deterministic concurrency with no heap, no
blocking, and no scheduler bargaining — and it keeps every size known ahead of
time, which is the whole point of the language: `concurrency(R) × block_size(R)`
per receiver, summed into the actor's region.

### `Ring.ck` — the bounded ring of fixed blocks

`Ring` is first-class stdlib, written in pure CkLang over the floor's
`Floor::{load, store, address_at}` word ops on one `Alloc::os_acquire`d region —
no loop, no Rust, straight-line block arithmetic (`tests/corpus/stdlib/Ring.ck`).
It is *the* load-bearing memory idea of the runtime: a receive slot is a ring of
blocks, a mailbox is a ring of slots, and the deterministic concurrency is
`concurrency × block_size` blocks in one ring. The shape is a fixed count of
fixed-size blocks, written in arrival order, read FIFO, recycled by cursor
advance — never freed, never grown, never blocked.

Its region is five header words then the blocks: `capacity`, `block_size`,
`read_cursor`, `write_cursor`, `count`. `install(capacity, block_size)` acquires
`40 + capacity × block_size` bytes once; every enqueue reuses a block. The write
cursor **cycles** — advance-in-a-fixed-ring, folding capacity back to 0 — it
never *bumps* (bump would mean allocate, which a ring never does). A full ring
plus another enqueue does not block and does not allocate: it raises
`RingFull::NoFreeBlock` and crashes the system. No backpressure — a parked value
would be unaccounted state outside every declared bound.

### `Wayward.ck` — a specialized ring of ways

`Wayward` (owner ruling: "Wayward is a specialized Ring") is a fixed rotating
slot-buffer, pure CkLang over `Alloc` offset arithmetic
(`tests/corpus/stdlib/Wayward.ck`). A *way* is `Alloc::slice(region, head ×
slot_size, slot_size)` — a fenced window carved by offsets, no syscall, no
allocation. `rotate` computes the next cursor by compare-and-wrap (`head + 1`,
folding to 0 at `slot_count`), and `lookback` addresses the way `k` rotations
back. It is functional — `rotate`/`lookback` compute cursors, they never mutate —
so where `Ring` is a FIFO of consumed blocks, `Wayward` is a rotating history of
addressable slots over the same one-region, cycle-the-cursor discipline.

## Errors, raises, and observation

An accountable failure is data and is returned in a union. A catastrophic
failure is raised with `Panic::raise(payload, hint)` or its cause-carrying
form. A payload composes `Error`, whose standard fields include the mandatory
hint, source location, bounded stack trace, and cause.

Raises are not ordinary return values. They unwind until an explicit `catch`
or the actor boundary. `defer` executes during that unwind. An unhandled raise
crashes the actor and is observable through the meta stream.

Soft assertions are different: they evaluate a predicate, emit an observation,
record failure state, and return. They never raise or stop the test body.

## Testing in the language

Testing is not a bolted-on framework — it is a language construct. A test is an
ordinary function marked with the `test` keyword:

```ck
fn notMain() -> Int {
  let n = 1;
  match n {
    0 -> 100
    1 -> 42
    _ -> 7
  }
}

test fn testNotMain() -> Unit {
  let m = notMain();
  Assert::check(m == 42, "m needs to be 42");
}
```

(`tests/corpus/match_int/ShouldCompileAndRun.ck`.) A `test fn` is discovered by
the compiler and run once in a supervised, sequential pass over a fresh arena;
its verdict — `TestPassed` / `TestFailed`, carrying each soft assertion's
observation — is emitted to the meta stream, not printed as a string
(`tests/corpus/stdlib/Test.ck`), and the suite's exit code is the summed failure
count. `Assert::check` / `Assert::equal` are soft: a failure records an
observation and continues (collect-all), so one run reports every failing
assertion at once.

**Effects make mocking baked-in, not bolted-on.** Because a function's side
channels are declared in its effect row, a test supplies them as parameters and
the framework injects a fresh mock per parameter — no setup ceremony, isolated by
construction:

```ck
fn say_hello(name: String) -> Unit effect Log {
  Log::info("Hi, " + name)
}

test fn say_hello(l: Log) {
  say_hello("Vincent");
  Assert::equal(l.entries[0].message, "Hi, Vincent", "logged the greeting");
}
```

The mock is part of the effect's contract: every `effect` declaration carries a
mandatory `test { … }` block (with its own `state { … }` storage and `seed fn`
setup), and the compiler refuses an effect that lacks one (`docs/effects.md`). So
a test of effectful code is possible by construction — the capability it uses is
exactly the thing that is mockable. (Note the one surviving `state { }`: the
actor-scope `state` block is retired, but the effect-mock `test { state { } }`
tier lives on — it is a mock's private storage, not an actor's.)

**Actors are tested the same way.** An actor's behavior is a `receive` handler
over its region; a `test fn` exercises it through the same mock injection, and the
observable result is read off the meta stream (a totally-ordered event sequence)
rather than by poking at actor internals. Pure cores are directly
`test fn`-provable — corpus stones such as `tests/corpus/tensor_fed/Probes.ck`
assert the pure arithmetic of an actor's kernels through `Assert` this way.

This is the AI-first loop made concrete: the test's parameter list documents what
layer it inspects, the mock is the contract, and the meta stream is the
structured feedback the author verifies against
(`docs/compiler-level-testing.md`).

## Floor boundary

`Floor.ck` is the closed machine boundary. It is the only module allowed to
write `intrinsic.<opcode>` bodies. Each such body is one pure machine or
syscall emission; ordinary stdlib code reaches it through `Floor::...` calls.

The floor contains:

- integer and floating arithmetic, comparisons, bitwise operations, shifts,
  and width conversions;
- typed `load`, `store`, and `address_at` operations;
- Linux system crossings for memory, file I/O, time, and sockets.

Everything above those leaves is ordinary CkLang. `Alloc`, `Bytes`, `Time`,
`Clock`, `Ring`, `Mailbox`, `Http`, `RouteParser`, `Meta`, `Test`, and the
numeric, literal, and operator layers demonstrate that rule. The one
deliberately non-1:1 grain is the recurring tick, `Floor::tick` — the
`setInterval` grain that registers a handler to fire every interval,
indefinitely. It is not a machine emission and not a loop the program runs, and
no second non-1:1 grain is ever added.

## Conformance examples

The following compact program uses the central rules together:

```ck
mod Example

record Region { offset: usize, size: usize }

fn sum(bytes: Region, len: Int) -> Int {
  let mut i: Int = 0;
  let mut total: Int = 0;
  while<4096> i < len {
    let value = Floor::load::<u8>(Floor::address_at(bytes, i::usize))::Int;
    total with mut total + value;
    i with mut i + 1;
  }
  total
}
```

This example is manifestly typed, uses a bounded loop, distinguishes offsets
from addresses, makes the width conversion explicit, and marks both mutations
with `with mut`. It requires no compiler-specific operation above the closed
floor.

## Design rationale

Why the language has this shape, decision by decision. Each entry is the choice,
its consequence, and the mainstream alternative it rejects — derived from
`README.md`, `CLAUDE.md`, and the plan docs. These are positions, not a
trade-off survey.

**Manifest typing over inference.** Every type is visible in the source; the
turbofish pins the rest. *Consequence:* lowering is decidable per node, there is
no global inference engine, and the signature is complete authorial context for
an AI reader. *Versus* Hindley–Milner / TypeScript-style inference, where a
term's type lives in a solver's head and must be reconstructed to be read.

**Closed sums over inheritance.** Data is records plus closed or-unions; `data`
is sugar. *Consequence:* a tag test is a set lookup, `match` is exhaustive over a
known set, and layout is C-shaped with no runtime type info. *Versus* class
hierarchies (C++/Java), where behavior is grafted through an open, extensible
tree and every dispatch is potentially virtual.

**Static coherence over vtables.** All dispatch is monomorphized generics plus
the trait coherence law — `Trait<T, …>::…` resolves to a concrete function at
compile time. *Consequence:* calls are direct, there are no method tables or
dictionaries, and the only indirection in the whole program is the one explicit
actor boundary. *Versus* vtable dispatch (C++ virtuals, Java interfaces, Go
interface values) and dictionary passing (Haskell type classes), which scatter
indirection across the object graph.

**Actors + rings over threads + locks + GC.** The actor is the only concurrency
unit and the only mutable persistent state; messages cross by copy into a bounded
ring, drained by a tick. *Consequence:* deterministic, bounded concurrency with
no shared mutable state, no lock protocol, and no runtime scheduler bargaining —
every size is known ahead of time. *Versus* shared-memory threads guarded by
locks (C++/Java/Go), which trade data races for deadlocks and make no size
calculable.

**Regions over heap/GC.** Each actor owns an arena, statically sized from its
reachable types and freed as one region at stop. *Consequence:* no garbage
collector, no free-list, no per-object `free`, no pauses — allocation is bump
arithmetic and reclamation is one `munmap`. *Versus* a tracing GC (Java/Go) or
manual `malloc`/`free` (C): the former unpredictable, the latter unsafe.

**Bounded-everything over dynamic.** Every collection, loop, recursion, arena,
and mailbox carries a compile-time maximum; `while<N>` and `rec<N>` are the loop
forms, and the one indefinite thing the surface refuses to spell as a loop is the
recurring tick. *Consequence:* arenas are exact and the runtime holds no
unaccounted state. *Versus* unbounded `while (true)`, growable vectors, and
unlimited recursion, which defer every size to runtime.

**Effects over ambient I/O.** A function's side channels are named in its effect
row, local and exact; the graph infers transitivity. *Consequence:* the signature
carries every capability, the row is a wireable manifest and a supply-chain
boundary, and there is no function coloring because the actor discharges the
effect. *Versus* ambient I/O (any function may `printf` or open a socket) and
contagious `async`/`IO` that stains every intermediate signature.

**Testing in the language over an external framework.** `test fn` is a language
construct; the effect mock is a mandatory part of every effect's contract; the
verdict is a structured meta-stream event. *Consequence:* effectful code is
mockable by construction, tests are isolated per invocation, and failures are
structured feedback an AI verifies against — not log strings to grep. *Versus* a
third-party test runner with hand-rolled mocks bolted on after the fact, where
mockability is an afterthought the type system does not guarantee.

The through-line: **you write modern, it runs 1960s, it observes 2030s.** Every
one of these choices was taken because it lowers simply onto the tiny floor; the
language refuses any feature whose runtime cost the floor cannot absorb, and the
breadth falls out of that refusal.

## Source of truth

The primary corpus sources for this description are:

- `tests/corpus/stdlib/Floor.ck` and `Floor.ckh` for scalar types and machine
  leaves;
- `Types.ck`, `Prelude.ck`, and `Operators.ck` for types, traits, coherence,
  operators, and conversions;
- `Alloc.ck`, `Arena.ck`, `Bytes.ck`, and `Bounds.ck` for regions, values,
  memory, and bounded execution;
- `LiteralDSL.ck` for user-declared literal syntax;
- `RouteParser.ck`, `Http.ck`, `Net.ck`, `Udp.ck`, and `Tcp.ck` for bounded
  parsing, spans, and protocol composition;
- `Time.ck`, `Clock.ck`, `Ring.ck`, and `Mailbox.ck` for time, the recurring
  tick, bounded delivery rings, and mailboxes;
- `Actor.ck`, `Supervisor.ck`, `Meta.ck`, `Test.ck`, `Assert.ck`, and
  `Panic.ck` for the actor substrate and registry, observation, tests, and
  raises.

The corpus README defines the corpus policy: these are positive examples of
the intended language, while deliberately invalid programs belong in the
dedicated parser, resolver, and type-test fixtures.
