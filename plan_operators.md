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
   precedence: 9,
   trait: Add<T>,
} (a: T, b: T) -> T = trait.add(a, b)

operator infix == {
   associativity: none,
   precedence: 5,
   trait: Equals<T>,
} (a: T, b: T) -> Bool = trait.equals(a, b)

operator prefix - {
   precedence: 11,
   trait: Neg<T>,
} (a: T) -> T = trait.neg(a)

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

- **`precedence`** is an integer; higher binds tighter (`*` at 10 binds before
  `+` at 9). The prelude owns the ladder for the built-in roster; user operators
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

## 3a. The bound is the trait — the valid operand set is emergent, never enumerated

The `trait:` field **is** the operator's bound. `trait: Add<T>` reads *"for any
`T` for which an `impl Add<T>` exists"* — and that set is defined in exactly **one**
place, the impls in `Prelude.ck`, and read nowhere else. The operator is
deliberately blind to which concrete types those are; it delegates. Add
`impl Add<i128>` and `+` works on `i128` with **no edit to the operator**. This is
the whole payoff of the indirection, and it is a law:

- **No operator declaration may enumerate its operand types.** A bound like
  `trait: Add<T> where T is u8 or T is u16 or …` is **forbidden**. It is a second
  copy of the impl list — a drift engine (add an impl, forget the clause, and a
  valid type is silently rejected); it re-hardcodes onto the operator the exact
  type knowledge the trait indirection exists to erase; and it **mis-uses `is`**,
  which in a generic bound ranges over **traits, not concrete types**
  (`where T is Show`, `where T is Iter` — [docs/traits.md](docs/traits.md)
  "Traits are bounds, not types"). The `trait:` field already carries the bound;
  a `where` clause restating it is redundant, and one enumerating types is wrong.

- **Rejection happens at resolution, not at the operator.** `"a" + "b"` is not a
  parse error and not an operator-specific error — it is an ordinary **unresolved
  `Add<String>`** (no such impl), the same failure any trait call gives when no
  impl matches. `String` reaches `++` (`Concat`), never `+`. Delete `impl
  Add<Int>` and `1 + 2` fails the same way — the operator did not change; its
  domain did.

- **Strict-in falls out of the single `T`.** The signature is `(a: T, b: T)` —
  **one** type variable — so `u8 + u16` does not unify and is a type error, not a
  silent widen. Mixed widths demand an explicit coercion (`a + b::u8`); the
  operator coerces nothing (plan_values_02 §1a — "strict in, strict out"). This is
  enforced for free by the shape of the declaration, not by an added check.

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
  `Operators.ck`-derived operator table (symbol → fixity, precedence, associativity,
  trait method) — settled and threaded exactly as the literal-claim table is in
  `plan_literals.md`, and as `VariantTags` / `IntrinsicTargets` are settled from
  the interner today. Rust holds the mechanism (precedence climbing); CkLang holds
  the content (which symbols, how they bind, what they mean).

## 6. The arch-tests (mandatory, error-level)

In `ck_driver/tests/architecture/main.rs`, error-level:

1. **The parser contains no hard-coded operator symbol or precedence**, and
   `ck_lower` contains no `hir::BinOp::<arith|cmp>` arm (the `&&`/`||`
   short-circuit pair is the sole allow-listed exception, with its control-flow
   justification). A precedence literal or a `"+" =>`-style symbol match in the
   parser, or a resurrected `BinOp::Add =>` in `binop_lower.rs`, is a build
   failure — the operator table lives in the prelude or the check fails.
2. **No operator declaration enumerates its operand types** (§3a). A grep of the
   `operator` declarations for a bound that names a concrete type
   (`where T is u8`, `T is i32`, …) rather than a trait is a build failure — the
   bound is the `trait:` field, and the operand set lives in the impls. This is
   the machine guard that the drift-engine enumeration cannot creep back.

## 7. Conformance matrix — positive **and** negative, gated (§3a made testable)

The bound rule (§3a) is only real if the compiler is proven to accept the right
operands **and reject the wrong ones**. A positive-only suite passes even if the
compiler wrongly accepted `"a" + "b"` or silently widened `u8 + u16` — so both
directions are **mandatory, error-level gates** in all three layers (build/unit,
pre-commit, CI — plan_execution.md §4). Each row is a corpus `.ck` / golden
`.cktest`.

**Positive — resolves to the exact leaf (prove the leaf, not just "compiles"):**

| expr | resolves to | lowers to | proves |
|---|---|---|---|
| `i32 + i32` | `impl Add<i32>` | `Floor.iadd` | signed add |
| `u32 + u32` | `impl Add<u32>` | `Floor.iadd` | **sign-blind — same leaf as signed** |
| `f64 + f64` | `impl Add<f64>` | `Floor.fadd` | float family |
| `i32 / i32` | `impl Div<i32>` | `Floor.sdiv` | signed → sdiv |
| `u32 / u32` | `impl Div<u32>` | `Floor.udiv` | **the split — different leaf, same trait** |
| `i32 < i32` | `impl Ord<i32>` | `Floor.slt` | signed compare |
| `u32 < u32` | `impl Ord<u32>` | `Floor.ult` | unsigned compare |
| `i32 >> n` / `u32 >> n` | `Shr<i32>` / `Shr<u32>` | `Floor.sshr` / `Floor.ushr` | arithmetic vs logical shift |

**Negative — a specific diagnostic, never a silent accept:**

| expr | must fail with | because |
|---|---|---|
| `"a" + "b"` | unresolved-impl error (no `Add<String>`) | String is not `Add`; use `++` (`Concat`) |
| `u8 + u16` | type-mismatch (operands not one `T`) | strict-in — no implicit widen; `a + b::u8` required |
| `3.0 % 2.0` | unresolved-impl error (no `Rem<f64>`) | `%` is integer-only (no float remainder leaf) |
| `a ^ b` | undeclared-symbol lex/parse error | `^` has no `operator` declaration (xor symbol unassigned) |
| `a == b == c` | parse error, parentheses required | `==` is `none`-associative (§2) |
| `a < b < c` | parse error, parentheses required | `<` is `none`-associative (§2) |
| *(delete the `+` declaration)* | `+` becomes a lex/parse error | the language declares its own syntax (§0) — a property gate |

Each positive row asserts the **exact `Floor` leaf** reached (lowering-inspection
or an exact-value runtime chain), so a mis-selection (`udiv` where `sdiv` was due)
is caught, not just "it compiled." Each negative row asserts the **specific error**
(its `E####` assigned when the traits/operators slices land), so a regression that
starts *accepting* a forbidden form is a red build. The delete-a-declaration row is
the direct test of §0's "remove the declaration and the symbol is a lex error"
claim — it is the proof the compiler holds no built-in operator.
