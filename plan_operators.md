# plan_operators.md — operators are declared in CkLang, not known to the compiler

This settles the **`operator` declaration**: a symbol, a fixity, a precedence, an
associativity, a trait witness, and a body — all in CkLang, in the prelude. The
compiler holds **no** table of what `+` means or how tightly it binds. The parser
becomes a generic precedence-climbing engine fed by the declared operator set,
exactly as the lexer is a generic engine fed by the declared literal set
(`plan_literals.md` — content in CkLang, a generic engine in Rust).

Depends on: **traits** (`plan_traits.md`) — an `operator` binds a symbol to a
trait method; **intrinsics** (`plan_intrinsics.md`) — those methods bottom out in
`Floor.*`. This is the slice where the `binop_lower` arms actually die.

It is not a log. It is the set of rules the code must obey, stated once.

## 0. The one principle — the compiler knows no operators

There is no built-in `+`. There is a symbol `+` that some prelude declaration
binds to `Add::add` with a precedence and an associativity. The compiler knows
only how to *parse a declared operator table* (precedence climbing) and how to
*desugar an operator application to its trait method*. Remove the declaration and
`+` is a lex error, the same way removing `Color`'s literal claim makes `#12ab34`
a lex error. The language declares its own syntax.

## 1. The declaration form — labeled, expressive over terse

The form is **labeled**, per the house rule (expressiveness and clarity over
terseness — we can sugar it later). A block of named fields carries the fixity's
attributes; the parameter list and body follow:

```ck
operator infix + {
   associativity: left,
   precedence: 6,
   trait: Add<T>,
} (a: T, b: T) -> T = trait.add(a, b)

operator infix == {
   associativity: none,
   precedence: 4,
   trait: Equals<T>,
} (a: T, b: T) -> Bool = trait.equals(a, b)

operator prefix - {
   precedence: 10,
   trait: Neg<T>,
} (a: T) -> T = trait.negate(a)

operator postfix ? {
   precedence: 11,
   trait: Try<T>,
} (a: T) -> ... = trait.unwrap(a)
```

- **`operator <fixity> <symbol> { … } (params) -> Ret = body`.** Everything is
  manifest in one place: no compiler-side operator table, no hidden precedence.
- **`trait:` is a witness parameter**, referenced as `trait` in the body — the
  operator is generic over any `T` for which the trait has an impl, and the body
  is `trait.method(...)`. Resolution picks the `(Trait, T)` impl by the
  operand type (coherence guarantees exactly one — `plan_traits.md` §2).
- **`infix` carries `associativity` and `precedence`.** `prefix` / `postfix`
  are unary, so they carry **`precedence` only** — associativity is meaningless
  for a one-sided operator and is a declaration error if written.

## 2. Precedence and associativity

- **`precedence`** is an integer; higher binds tighter (`*` at 7 binds before
  `+` at 6). The prelude owns the ladder for the built-in roster; user operators
  slot into the same numeric space.
- **`associativity`** is `left`, `right`, or `none` (infix only).
- **Same precedence + `none`, or two `none`-associative operators adjacent at the
  same precedence, is a parse error demanding parentheses** — never a silent
  left/right guess. This is CkLang's no-ambiguity stance: an expression whose
  grouping is not forced by the declarations must be forced by the programmer.
  `a == b == c` (with `==` at `none`) does not parse; `(a == b) == c` does.

## 3. The desugar — one law, Primitive and POD alike

`a + b` where `a, b : T`:

1. the parser, climbing by the declared precedence, forms the application of the
   `infix +` operator to `a` and `b`;
2. it desugars to the operator's body, `Add::add(a, b)`;
3. resolution selects the unique `impl Add<T>` (coherence);
4. for `T = Int` that impl's body is `Floor.iadd(a, b)` → `intrinsic.iadd`;
   for `T = Money` it is the user's CkLang body.

The Primitive case and the POD case travel the **identical** path; the only
difference is how deep the impl body is. No `match` on `Int`, no
direct-instruction shortcut in the compiler.

## 4. The short-circuit carve-out — `&&` / `||` are not trait operators

`&&` and `||` are **control-flow operators**, not value operators, and are the
one category the `operator`/trait mechanism does **not** cover: a trait method
call evaluates both arguments, which would destroy short-circuit. They keep their
current lowering — `a && b ≡ if a then b else false`, `a || b ≡ if a then true
else b` — a `Branch` + merge-block CFG desugar (`binop_lower.rs:49`,
`lower_short_circuit`), which is **not** a floor leaf and **not** a trait. The
operators slice leaves this arm in place; it is control flow, and the §6
arch-test explicitly exempts it. (`!` is prefix logical negation over `Bool` and
*can* be an ordinary `operator prefix`, since it is total and eager.)

## 5. What dies, and what the parser becomes

- **Dies:** the compiler's hard-coded operator parsing/precedence and the
  `binop_lower` `BinOp`-match arms (`plan_traits.md` §5). After this slice, the
  only `BinOp` left in the pipeline is the `&&`/`||` control-flow pair.
- **Becomes:** the parser is a **generic precedence-climbing engine** driven by a
  `Preamble`-derived operator table (symbol → fixity, precedence, associativity,
  trait method) — settled and threaded exactly as the literal-claim table is in
  `plan_literals.md`, and as `VariantTags` / `IntrinsicTargets` are settled from
  the interner today. Rust holds the mechanism (precedence climbing); CkLang holds
  the content (which symbols, how they bind, what they mean).

## 6. The arch-test (mandatory, error-level)

In `ck_driver/tests/architecture/main.rs`, error-level: **the parser contains no
hard-coded operator symbol or precedence**, and `ck_lower` contains no
`hir::BinOp::<arith|cmp>` arm (the `&&`/`||` short-circuit pair is the sole
allow-listed exception, with its control-flow justification). A precedence
literal or a `"+" =>`-style symbol match in the parser, or a resurrected
`BinOp::Add =>` in `binop_lower.rs`, is a build failure — the operator table
lives in the prelude or the check fails.
