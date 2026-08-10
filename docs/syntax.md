# Grammar and Syntax

## The orthogonal four-symbol rule

CkLang uses four punctuation operators, each with exactly one meaning. Together they cover every navigation primitive in the language without overlap.

| Symbol | Job | Examples |
|---|---|---|
| `::` | Path into a type or module; project a type member | `FileErr::NotFound`, `Foo::X`, `parser::split`, `File::open` |
| `.` | Member access on a runtime value | `f.close()`, `character.statistics["int"].value` |
| `<>` | Generic type parameters | `List<T>`, `Map<String, Int>` |
| `[]` | Indexing into a value | `arr[0]`, `dict["key"]` |

Punctuation tells you what kind of thing you are touching before you read the identifier:

- `Foo::bar` reaches into the *type* or module `Foo`. As a **type-member projection**, `Foo::X` names a member of the type `Foo` *as a type* — the declared type of field `X` for a record, the variant type for a sum (see [types.md](types.md#projecting-a-type-member-tm)).
- `foo.bar` reaches into the *value* `foo`. `.` reads a member's value (`foo.x`); `::` names a member's type (`Foo::X`). The two never overlap.
- `List<T>` parameterizes a type.
- `xs[i]` indexes a value.

No overlap. No context disambiguation. As a side effect, this is a free index for tools — `grep '::'` finds every type/module reference; `grep '\.'` finds every value access.

## The wildcard `_`

`_` is the wildcard. It appears in two positions, with the same meaning in both: "something here, I don't need to name it."

- **Patterns**: `match x { _ -> default }`, `User { name, .. } = u`
- **Type positions**: `List<_>`, `where T is not List<_>`

## Disambiguating `<>` from comparison — and the universal turbofish

In *type position*, `List<T>` is unambiguous — comparison operators cannot appear inside types.

In *value position*, `foo<bar>(x)` would be ambiguous: two comparisons, or one generic call? CkLang resolves this by requiring `::` before generic arguments in value position — the same path operator doing its existing job. Locked 2026-05-28, amended to the two-surface law 2026-07-17: `::` after a value carries **two distinct operators**, told apart by the character right after it. `x::<T>` — starting with `<` — is **specialization**: it fills a still-unresolved generic parameter `x` already has, and does not itself change the value. `x::T` — starting with a letter, naming the whole target type — is **coercion**: it converts `x`'s value into `T`. The two are never interchangeable spellings of one turbofish; writing a coercion with angle brackets on a value receiver (`8::<u8>`) is **E0747**, ill-formed.

```
// Type position — no `::`, no ambiguity
fn parse_all<T>(input: List<String>) -> List<T> { ... }

// Value position — `::` disambiguates; the next character says which operator:
xs = parse_all::<Int>(input)       // specialization — generic call
v  = List::<String>::new()         // specialization — generic constructor call
m  = Maybe::None::<Int>            // specialization — payload-free variant reference
xs = []::List<Int, 12>             // coercion — empty list literal, letter-led (names the full target type)
n  = 8::u8                         // coercion — fixed-width numeric literal, letter-led
```

If `::` is absent, `<` is comparison. Zero lookahead, zero ambiguity, no new mechanism.

The two surfaces above share one parser rule — a `Turbofish` CST node attaches at the path segment / literal, and the character right after `::` (`<` vs. a letter) picks the operator — but they are different type-checker operations: specialization pre-fills a generic's type arguments, coercion reshapes the value into the named target. See [inference.md · Turbofish](impl/type-system/inference.md#turbofish-the-universal-explicit-pin).

There is **no** literal-suffix sugar (`8_u8`). The turbofish is the one syntax; sugar is deferred until a load-bearing case justifies it.

## Method calls and their root form

A method call written with `.` is **sugar**. Its **root form** is a path call that names the function's trait (or module) with `::` and passes the receiver as the first argument:

```
p.show()                    // sugar — the everyday form
Show::show(p)               // root form — what it desugars to
```

The `.` form is the day-to-day driver; the `::` root form is what the compiler resolves to. Both compile to the same call. The root form is always available and always says which trait it reaches, so the name resolver binds it directly; the sugar needs the receiver's type to pick the trait, so it is resolved later (with the type checker) and is unavailable when that pick is ambiguous. See [traits.md](traits.md#method-call-sugar--planned-added-later) for the resolution rule.

Referencing the function itself — rather than calling it — always uses the `::` root form:

```
File::open                  // the open function as a value
paths.map(File::open)       // pass it as a callback
```

## Boolean operators: type-algebra vs. value-algebra

CkLang's boolean operators split STRICTLY across two algebras, and the two never mix in one expression (locked 2026-05-28):

- **Type-algebra (over types and type predicates):** `and`, `or`, `not`, `is`, `is not` — keywords. See [traits.md](traits.md) for the full constraint algebra. In type position, only `or` currently produces a type (a union); `and` is constraint-only.
- **Value-algebra (over runtime boolean values):** `&&`, `||`, `!`, `==`, `!=`, `<`, `<=`, `>`, `>=` — symbolic operators. The value-logical `&&` / `||` / `!` (B6a) operate on `Bool` values, produce `Bool`, and are the SYMBOL layer of the owner's three-layer taxonomy (type logical = the WORDS above; value logical = these SYMBOLS; bitwise = `&`/`|`/`<<`, a separate symbol set). `&&` / `||` **short-circuit** (the language has effects, so short-circuit is observable): `a && b` evaluates `b` only when `a` is true; `a || b` evaluates `b` only when `a` is false. `!a` is boolean negation. A non-`Bool` operand is a compile error (E0741).

**No mixed-semantics expression.** `x is Int && x > 0` is not a single guard, because `is` lives in the type-algebra and `&&` in the value-algebra. To express both checks the user writes **two sequential guards**, each pure in its own algebra — they compose by layering narrowings, and the [TY7 narrowing recognizer](impl/type-system/TY7-exhaustive-match-and-narrowing.md) handles each algebra independently:

```
Assert::guard(x is Int)   // type guard — narrows x to Int
Assert::guard(x >= 0)     // value guard — narrows the runtime range
```

This keeps every algebraic predicate decidable in its own substrate.

### Value-position precedence (locked 2026-06-03)

The type-algebra operators are value-producing in expression position (a guard predicate is a `Bool`), so they take their own precedence tier — **looser than every value-algebra operator**, including `with`. Tightest-to-loosest:

| Operator | Form | Associativity |
|---|---|---|
| `is` / `is not` | `value is Type` / `value is not Type` — left side is any value expression, right side is a **single** type (a path with optional generic arguments, **no top-level `or`**) | non-associative |
| `not` | `not Pred` (prefix) | right |
| `and` | `P and Q` | left |
| `or` | `P or Q` | left |

Two consequences fall out of "the `is` right side is a single type, and value-position `or` is the logical connective":

- `x is Cat or x is Dog` parses as `(x is Cat) or (x is Dog)` — the `or` joins two `Bool` tests, it does **not** build a `Cat or Dog` union on the right of one `is`. The [TY7 narrowing recognizer](impl/type-system/TY7-exhaustive-match-and-narrowing.md) collapses that same-value disjunction back to a `Cat or Dog` narrowing. To test against a union in one `is`, parenthesize the type: `x is (Cat or Dog)`.
- Because the tier is looser than `with`, `q with p is Admin` reads as `(q with p) is Admin`, and `not x is Int` reads as `not (x is Int)` (`is` binds tighter than `not`).

The **value-logical symbols** (B6a) take conventional precedence: `!` binds tighter than every comparison (`!a == b` is `(!a) == b`), and `&&` / `||` bind **looser** than the comparisons but tighter than the type-algebra tier — `&&` tighter than `||` — so `a == b && c == d` parses as `(a == b) && (c == d)`. These are DISTINCT from the type-algebra `and` / `or` / `not` above (the two algebras never mix in one expression).

`is not` is two tokens (`is` then `not`); the lexer never fuses them, so the parser consumes the trailing `not` as the negation of the type-test rather than as a prefix `not` on the right-hand type.

## List patterns

Lists pattern-match with bracket-delimited shapes. The spread sigil is `..`, consistent with record `..` for "ignore unmatched fields":

```
match xs {
  []          -> "empty"
  [x]         -> "single: " + x.show()
  [x, ..rest] -> "head: " + x.show() + ", rest: " + rest.show()
  [..init, y] -> "init then last: " + y.show()
}
```

| Pattern | Matches |
|---|---|
| `[]` | The empty list. |
| `[x]` | Exactly one element. Binds `x`. |
| `[x, y]` | Exactly two elements. Binds both. |
| `[x, ..xs]` | One or more elements. Binds head `x`, rest `xs` (possibly empty). |
| `[..xs, y]` | One or more elements. Binds init `xs` (possibly empty), tail `y`. |
| `[x, ..mid, y]` | Two or more elements. Binds head, middle, tail. |

Patterns nest as expected:

```
match results {
  []                        -> default
  [Some(first), ..]         -> first
  [None, ..rest]            -> first_some(rest)
  [..]                      -> fallback
}
```

`[]` is also the literal for constructing an empty list — see [Collection literals](#collection-literals) for how its element type and size bound are fixed.

The same `..` is used in record patterns to ignore unmatched fields. One sigil, one job ("everything else here"), consistent across patterns.

## Collection literals

`[e1, e2, …]` constructs a list; `[]` is the empty list. A list literal types as a **bounded** `List<Elem, Bound>` ([bounded collections](types.md) — every collection carries its max size). Both the element type and the bound come from the literal itself, never from a surrounding annotation, because inference is [synthesis-only](impl/type-system/inference.md#turbofish-the-universal-explicit-pin): the literal must produce its own complete type.

- **Element type** — always the type synthesized from the first element (a list is homogeneous — one `Elem`); every element must then be assignable to that element type, a mismatch is **E0714**. There is no turbofish to override it independently — reshaping a list's element type is a coercion into a whole named target type, not a partial pin.
- **Size bound** — the literal's own length when no coercion targets a different one. A literal holding more elements than a coerced bound allows is **E0715** (designed-in over-capacity rejection).

```
let a = [1, 2, 3];                // List<Int, 3>     — element + bound both synthesized
let b = [1, 2, 3]::List<Int, 12>; // List<Int, 12>    — coerced to a larger capacity
let e = []::List<Int, 12>;        // List<Int, 12>    — empty, coerced to bound 12
```

Because `[1, 2, 3]` is `List<Int, 3>` and generics are invariant (`List<Int, 3>` and `List<Int, 12>` are distinct types), assigning a literal into a wider-bounded slot requires a coercion — write `[1, 2, 3]::List<Int, 12>`. This is the coercion surface (§1b of `plan_values_02.md`): letter-led, naming the full target type, because the receiver is a value.

A **bare empty literal** (`[]` with no turbofish) is **E0713**: there is no element to synthesize from and no length to take a bound from, so resolving it needs one of the two turbofish surfaces — `[]::<T>` **specializes** `T` alone (yielding a bound-0 empty list), `[]::<T, N>` specializes both parameters (the E0713 message's suggested form), or `[]::List<T, N>` **coerces** the empty into a bound-`N` list.

> Until the prelude/stdlib registers the built-in `List` type, a list literal — like a `List<Int, N>` *annotation* — types to `Unknown` rather than a concrete nominal. The element/bound rules, the homogeneity check, and E0713–E0715 all apply regardless; only the final nominal awaits the `List` declaration.

## Pattern guards with `when`

A match arm may carry an additional boolean predicate via `when`, evaluated against the bindings produced by the pattern. If the predicate is `false`, the arm does not fire and matching continues to the next arm.

```
match (req.method, path) {
  ("GET",  p) when Path::matches(p, "/users/{id}") -> get_user(p)
  ("GET",  p) when Path::matches(p, "/orders/{id}") -> get_order(p)
  ("POST", "/users")                                 -> create_user(req.body)
  _                                                   -> Response::not_found()
}
```

The `when` predicate may reference any pattern binding and may call pure functions. It may not call effectful operations (predicates must be observation-free).

## Function declaration rules

CkLang functions have no optional parameters and (almost) no overloads. Every call site lists every argument; every declaration has a single signature.

```
fn split<T>(input: String, sep: Char) -> List<T> or ParseErr
fn split<T>(input: String) -> List<T> or ParseErr   // ERROR: overload not allowed
fn split<T>(input: String, sep: Char = ',') -> ...  // ERROR: default param not allowed
```

This rule applies everywhere a function is declared: module-level `fn`, trait methods, actor slots, user helpers inside actors. The only exception:

### Overloads in effect declarations

`effect Foo { ... }` declarations may overload op names. Providers (`mod X provides Foo`) must mirror every overload shape. This carve-out exists because effects are curated capability bundles where same-name-different-signature has clear meaning — `Panic::raise(payload, hint)` and `Panic::raise(payload, hint, cause)` are recognizably the same operation with a structural extension, not two unrelated functions colliding on a name.

```
effect Panic {
  fn raise<T>(payload: T, hint: String)                -> Nothing
  fn raise<T>(payload: T, hint: String, cause: Error)  -> Nothing
}

// A provider is a module: `provides Effect` sits on the header line, and
// the file's top-level fns implement the operations (see modules.md).
// File: src/Providers/RuntimePanic.ck
mod RuntimePanic provides Panic

fn raise<T>(payload: T, hint: String)               -> Nothing { … }
fn raise<T>(payload: T, hint: String, cause: Error) -> Nothing { … }   // mirror required
```

Outside `effect` declarations, the rule is absolute. Optional behavior is expressed by passing a union (`String or EmptyString`), a sentinel (`Error or NoCause`), or a record argument with defaulted fields — not by overloading the function or defaulting its parameters.

The rationale: in an AI-first language, one mechanism per concern beats two mechanisms doing nearly the same thing. Overloads make call-site resolution context-sensitive in a way that hurts both grep-ability and AI generation. The effect-op carve-out is narrow enough that the no-overload aesthetic still holds everywhere a user writes code.

## Statements

A function body, a lambda block body, and any other `{ ... }` block is a sequence of zero or more **statements** followed by an optional **trailing expression**. The trailing expression is the block's implicit return value; if it is absent the block returns `Unit`.

```
Block         ::= { Stmt* Expr? }
Stmt          ::= LetStmt | ExprStmt | BlockExprStmt
                | CatchStmt | DeferStmt | ReturnStmt
                | ForStmt | WhileStmt
LetStmt       ::= let Pattern = Expr ;
ExprStmt      ::= Expr ;
BlockExprStmt ::= IfExpr | MatchExpr
CatchStmt     ::= catch ( Pattern ) Block
DeferStmt     ::= defer Expr ;
ReturnStmt    ::= return Expr? ;
ForStmt       ::= for Pattern in Expr Block
WhileStmt     ::= while < IntLit > Expr Block
```

There is no `assert` statement. `assert` is not a keyword: the ambient `Assert` effect's operations (`Assert::guard(p)`, `Assert::check(p, hint)`, …) are ordinary path-expression calls and parse as an `ExprStmt` (see [assert.md](assert.md)). The narrowing recognizer for `Assert::guard` is a later-stage concern, not a grammar one.

Eight shapes, one terminator: every statement except `BlockExprStmt`, `CatchStmt`, `ForStmt`, and `WhileStmt` ends with `;`. The exceptions are block-bodied — the closing `}` is the terminator, mirroring how `fn`/`impl`/`trait` declarations close at their own brace. The trailing expression in a `Block` has no `;` — that is exactly how the grammar distinguishes "this expression is the result" from "this expression is a statement and the result is the next thing".

**`BlockExprStmt` — the two brace-terminated primaries in statement position** (owner ruling, 2026-08-10). `if` and `match` are *expressions*: they compose with every operator, and in a block's trailing slot they are the block's value. But an `if` written for its effect rather than its value is a statement, and it closes at its own `}` like every other block-bodied form:

```
if parts.empty {
  Log::warn(ParseErr::Empty.show());
}
Log::info("parsed");
```

The `;` remains **legal**, not required — `if c { … };` and `match x { … };` still parse. Two rules bound this, and both turn on the token the expression *ended* on, never the one it started on:

- It must genuinely end at a brace. `if c { 1 } else { 2 } + n` starts with `if` but ends on `n`; it is an ordinary `Expr` and still needs its `;`. Same for `match x { … }.field`.
- The trailing slot still wins. An `if` immediately before the block's `}` is the block's value, not a statement — which is what makes `fn f() -> Int { if c { 1 } else { 2 } }` return an `Int`.

A value-yielding `if`/`match` in statement position discards its value with no diagnostic, exactly as `for` and `while<N>` do.

**Why `let` and `;` when bare bindings would look prettier.** Dropping the keyword and the terminator (`x = expr` on a line of its own) is visually lighter, and several modern languages do it. CkLang doesn't, on purpose: this is an AI-first language, and `let` and `;` are *greppable*. `grep '^\s*let '` finds every binding; `grep ';'` finds every statement boundary. A bare-assignment surface forces tooling and AI agents to do a parse to recognize structure that an explicit marker hands them for free. Verbosity is the point — same reason `::` and `.` are split, same reason every effect must be listed in the signature. The prettier surface is the wrong tradeoff for the class of reader the language is designed around.

```
fn run(input: String) -> Int {
  let parts = Parser::split::<Int>(input, ',');
  let first = parts[0];
  let doubled = parts.map((x: Int) => x * 2);
  first + doubled.sum
}
```

Rules:

- **`let` is the only binding keyword.** There is no `var`, no `const` inside blocks, no `:=`. One mechanism per concern; one shape for "introduce a name that holds a value".
- **Type annotations on `let` are optional.** `let x: Int = 0;` and `let x = 0;` are both legal; the second relies on inference. There is no `let x: Int;` form — a binding without a right-hand side has no value to introduce.
- **`;` terminates every statement.** It is not a separator: `{ a; b; }` is legal (the block returns `Unit`), and `{ a; b }` is also legal (the block returns `b`). The `;` always ends the *previous* statement.
- **The trailing expression is optional.** `{ let x = 1; }` is well-formed: the function returns `Unit`. `{ let x = 1; x }` returns `x`.
- **Newlines are not statement terminators.** Whitespace, including newlines, is trivia. The grammar reads identically with or without them; the formatter picks the canonical layout.

`catch`, `defer`, and `return` are additional statement forms whose semantics live in [errors.md](errors.md). The parser grammar above is the surface; the design pages describe what each one means at runtime. `assert` is **not** in this list — `Assert::*` is an ordinary call-expression (an `ExprStmt`); its model lives in [assert.md](assert.md).

### Conditionals: `if`

```
IfExpr     ::= if Expr Block ElseBranch?
ElseBranch ::= else (IfExpr | Block)
```

The condition is an `Expr` of type `Bool` — a non-`Bool` condition is **E0754**, the same law a `when` guard is held to. Both branches are `Block`s: there is no brace-less single-expression form, and no ternary operator.

**`if` is an expression, and it is sugar for `match`.** CkLang has exactly one branch primitive; `if` adds no node to the HIR, no Floor IR form, and no code generator arm. The resolver rewrites it:

```
if cond { then } else { else }   ==>   match cond { g when g -> then, _ -> else }
```

`g` is a synthetic binder: the condition is evaluated **once** into it and the guard reads it back. Everything `match` can do in a position, `if` can do there too — and everything it cannot, `if` cannot either. Being an expression, it composes:

```
let size = if n > 100 { Size::Large } else { Size::Small };   // let initializer
render(if dark { Theme::Night } else { Theme::Day });          // call argument
fn classify(n: Int) -> Int { if n < 0 { 0 } else { 1 } }       // block's value
```

**`else if` chains are not a separate form.** `else` is followed by either a `Block` or another `IfExpr`, so a chain is just nesting, to any depth:

```
if score > 89 {
  Grade::A
} else if score > 79 {
  Grade::B
} else {
  Grade::C
}
```

**The `else`-less form is a guard, not a value.** `if cond { … }` with no `else` yields `Unit` — the synthesized else-branch is the empty block. Because both branches must agree in type, a bare `if` whose then-branch yields a value is a type error at the arm union; there is no implicit discard. In statement position it needs no `;` (`BlockExprStmt`, above), which is the shape most `if`s take:

```
if attempts > limit {
  Log::warn("giving up");
  return;
}
```

### Loops

`for Pattern in Expr Block` iterates `Expr` and binds each element to `Pattern` inside `Block`. Like `CatchStmt`, the body's closing `}` is the terminator — there is no trailing `;`.

`while<N> Expr Block` (owner decision 2026-07-02, [decisions-scheduler-model.md](decisions/decisions-scheduler-model.md) "Loops") re-runs `Block` while `Expr` (a `Bool`) holds, for **at most `N` iterations**. It is a block-bodied statement exactly like `for` — the closing `}` is the terminator, no trailing `;`, and iteration is a statement (never an expression) for BOTH loop forms — the declared bound is mandatory grammar, the iterative twin of `rec<N>`. **There is NO unbounded loop construct in the language**: anything that wants to run indefinitely is not a loop — it is a scheduled actor (a spinning `while (true)` at CkLang's speeds would burn the CPU down; indefinite execution lives in exactly one place, the scheduler's park). A bare `while` is the hard parse error E0123. **The bound is enforced at runtime** (MA1.2): beginning iteration `N + 1` while the condition still holds raises `IterationBound::Exceeded` through the ordinary raise machinery — trappable, and untrapped it crashes the actor with the boundary report — the bounded-everything family's uniform rule (`rec<N>` → StackOverflow, the arena → `OutOfMemory::Exhausted`, `while<N>` → `IterationBound::Exceeded`).

```
fn each(xs: List<Int, 64>) -> Unit {
  for x in xs { log(x); }
}

fn count_up() -> Unit {
  for i in 0..10 { log(i); }         // integer range with manifest endpoints
}

fn print_typed(users: List<User, 8>) -> Unit {
  for u: User in users { log(u); }   // type-asserting pattern binder
}

fn discard(xs: List<Int, 64>) -> Unit {
  for _ in xs { tick(); }            // wildcard binder; iterate for side effects
}

fn drain(q: Queue) -> Unit {
  while<128> q.has_more { step(q); } // declared bound: at most 128 iterations
}
```

Rules:

- **Two loop primitives, both bounded.** `for-in` iterates a bounded sequence (bounded by construction — the iterable carries its bound); `while<N>` carries its bound in the syntax. There is no bare `while`, no `loop`, no `do-while`: everything else reduces to `match`-based recursion (itself bounded, `rec<N>`) or a scheduled actor. *(Superseded 2026-07-02: v0's original "one loop primitive, no `while`" rule gave way to the owner's `for` + `while<N>` decision — recursion-only looping is not enough, and the mandatory bound keeps the bounded-everything lock intact.)*
- **The binder reuses the pattern grammar.** Any pattern that can appear on the left-hand side of `let` can appear after `for` — bare ident (`for x in ...`), wildcard (`for _ in ...`), type-assert (`for x: T in ...`), constructor (`for Some(v) in ...`), list pattern (`for [head, ..tail] in ...`). Refutability rules belong to the resolver / pattern checker, not the grammar — a `for` binder must be irrefutable, exactly like a `let`'s (E0731).
- **The iterable must be bounded.** The grammar accepts any expression and stops at the body's opening `{` (the same Pratt-termination property `match` uses for its scrutinee); the type checker then admits exactly two shapes (MA1.1's bootstrap scope): a **bounded `List<T, N>`-typed value** (element type flows to the binder) and an **integer range** `a..b` / `a..=b` with manifest `Int` endpoints (E0734; the binder is `Int`). Anything else in iterable position is the hard error E0733 — there is no unbounded iteration. A range is NOT a first-class value: its one legal position is the `for` iterable slot (E0735 anywhere else); no general Range type exists.
- **The body is a real `Block`.** All slice-12+ statement forms work inside a `for` body, including nested `for` loops and `return` / `defer` / `catch`. Loop-control keywords (`break`, `continue`) are not in v0 — early exit goes through `return` or by raising into a `catch` ([errors.md](errors.md)).
- **`for` evaluates to `Unit`.** Iteration is a statement, not an expression. A block whose trailing expression is a bare `for` therefore evaluates to `Unit`; if the function needs a non-`Unit` result, accumulate it with `let`-bindings outside the loop and use that name as the trailing expression.

Why so few loop primitives at all, in an actor-first language. The actor model handles concurrent control flow; `for` / `while<N>` are for synchronous iteration over in-hand work. Most "loop"-shaped tasks in CkLang are either (a) message-driven (actor `receive`), (b) recursive over a `data` shape (`match`-and-recurse), or (c) higher-order operations on collections (`xs.map(...)`, `xs.fold(...)`). `for` exists for the remaining case — emit a side effect for each element of a known sequence — and `while<N>` for its condition-driven twin, where higher-order forms read worse than a direct sequence-and-statement shape.

**Bare `return` in `-> Unit` functions.** `return;` is shorthand for `return ();` in a function whose declared return type is `Unit`. It exists only for early exit — when the function would otherwise fall through to its implicit `Unit` return at the bottom of the block. First-return-wins (see [errors.md](errors.md#returns-and-precedence)) applies identically to bare and typed returns. No special "no value present" clause is needed: blocks without a trailing expression already return `Unit` by the rule above, and bare `return` is just the explicit spelling of that same value.

**The trailing expression's type must match the declared return type.** A `-> Unit` function whose body ends in an expression of type `Int` is a compile error:

```
fn useless() -> Unit {
   let i: Int = 3 + 5;
   i                          // ERROR: trailing expression has type Int, function declares -> Unit
}
```

There is no implicit "discard the trailing value if the function returns Unit" rule. The fix is one of: end the statement with `;` so the value is explicitly discarded (`i;`), drop the line entirely, or change the function's declared return type to `Int`. The compiler picks the most likely intent and suggests the matching edit. The general rule: implicit return is *return*, with all the type-checking that the word implies. `Nothing` coerces into any type (see [types.md](types.md#the-nothing-type)), so a trailing expression of type `Nothing` (a `Panic::raise` call) satisfies any declared return type — but nothing else coerces *into* `Unit`.

## Mutation: `with` and `with mut`

CkLang has **one** mutation operator. There is no bare `=` reassignment statement — `x = expr` is not a statement form (see the grammar above) — so that every place a value changes carries the word `mut` and is greppable: `grep 'with mut'` finds every mutation in a program, the same discipline `let` and `;` carry for bindings and statement boundaries. Verbosity is again the point.

A value is changed by `with`, in one of two modes that differ by a single keyword:

- `x with { f: v, … }` — **copy.** Produces a *new* value with those fields overridden; `x` is unchanged. Works on any binding. This is the record update / projection operator ([records.md](records.md#update)).
- `x with mut { f: v, … }` — **in-place.** Mutates `x`'s interior and evaluates to `Unit`. The receiver must be a **mutable (`uniq`)** binding — a `let mut` local, an actor `state` field, or a `uniq` builder such as a `Buffer` ([impl/memory-model/capabilities.md](impl/memory-model/capabilities.md)). `with mut` on a non-`mut` binding is a compile error.

`with mut` has a second shape for replacing the **whole** value instead of patching fields: a bare expression in place of the brace block.

```
let mut i: Int = 12;
i with mut 13;                        // whole-value replace
i with mut i + 1;                     // the accumulator / counter idiom (no bare `=`)
buf with mut { len: buf.len + 1 };    // patch named interior fields
```

The brace form patches the named fields; the bare-expression form replaces the value. `with mut {` is therefore always a field patch, never a block — exactly as `with {` is today.

The split puts the **cost in the source**: `with` allocates and copies (O(size)); `with mut` mutates in place (O(1)) and is available only where the capability model proves a single live, mutable reference. Copy-vs-mutate is the author's visible, greppable choice — never an optimizer's invisible one (the banned covert-cost rewrite, [stdlib/type_buffer.md](stdlib/type_buffer.md), [impl/memory-model/buffers-and-spans.md](impl/memory-model/buffers-and-spans.md)).

The **storage** of a mutable binding is likewise fixed by what it is, not by an optimizer: a scalar `let mut` local is a **register value** — mutation is ALU, no memory (a scalar local provably never escapes, so this is total, not an optimization) — while an actor `state` field is **memory**, and mutation is a visible store into the actor's persistent, observable state region (owner ruling, 2026-07-18 · "option b").

`freeze` is the one *transition* off the mutable side: it consumes a `uniq` value and hands its storage to an immutable one (`uniq → imm`); after `freeze` the original binding is dead. The static checker that enforces "`with mut` / `freeze` only on a live `uniq` binding" is the ownership pass ([M4](impl/memory-model/M4-ownership-checker.md)); `send` is the transport that moves an `imm` value to another actor ([capabilities.md](impl/memory-model/capabilities.md)).

## Lambda syntax

Anonymous functions use parentheses around parameters and `=>` to introduce the body:

```
(x: Int) => x * 2
(x: Int, y: Int) => x + y
() => 42
(p: Path) => {
  let bytes = File::read(p);
  parse(bytes)
}
```

Rules:

- **Parameters always go in parentheses**, even single-param. No paren-less `x => ...` form. This matches the "every two functions look the same" aesthetic — a single-param lambda has the same shape as a multi-param lambda and as a `fn` declaration.
- **Parameters are annotated, never inferred.** Write `(x: Int) => x * 2`, not `(x) => x * 2`. The language infers no lambda parameter type from the surrounding higher-order call — a lambda is as self-describing as a `fn`, so reading it tells you the parameter types without resolving what it is passed to. This is the AI-first rule (every parameter carries its type) applied uniformly. The return type is the body's type and is not annotated.
- **The body is either a single expression or a `{ ... }` block.** Block bodies follow the implicit-return rule (last expression is the value).
- **`=>` is distinct from `->`.** `->` is the function-return-type arrow in declarations (`fn foo() -> Int`); `=>` is the lambda-body arrow. They never appear in the same grammar position, so even a fast reader can tell which one they are looking at.
- **`|` is not in the grammar.** Lambdas do not use pipe delimiters. The `|` character is unused at the language level.

Lambdas are values: pass to higher-order functions, store in variables, return from functions. Because their parameters are annotated, a lambda's full type is readable from the lambda itself — `let f = (x: Int) => x * 2;` needs no surrounding context to type.

## Worked example

```
// File: src/Main.ck
mod Main

actor Main {
  spawn() -> Unit effect File, Log {
    let paths: List<Path> = list_of("/tmp/a", "/tmp/b");

    let parts: List<Int> = Parser::split::<Int>("1,2,3", ',');   // :: module path, <> type args
    let first   = parts[0];                                       // [] index
    let doubled = parts.map((x: Int) => x * 2);                   // . value access

    if parts.empty {
      let err = ParseErr::Empty;                                  // :: variant access
      Log::warn(err.show());                                      // :: effect operation
    }

    let open_all = paths.map(File::open);                         // :: effect operation reference
  }

  test {}
}
```

Every line carries one and only one kind of operation per symbol.

## Formatting

There is one canonical formatter. It has no options.

Format on save. Format in CI. Format as a unit test. All three layers, no bypass. This is non-negotiable for the same reason as in Go: it removes a class of stylistic debates and ensures every diff is meaningful.
