# plan_operators.md — operators are declared in CkLang, not known to the compiler

This settles the **`operator` declaration**: a symbol, a fixity, a precedence, a
trait witness, and a body — all in CkLang, in the prelude (there is **no**
associativity — §2). The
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
binds to `Add::add` with a precedence. The compiler knows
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
   precedence: 9,
   trait: Add<A, B, R>,
} (a: A, b: B) -> R = trait.add(a, b)

operator infix == {
   precedence: 5,
   trait: Equals<T>,
} (a: T, b: T) -> Bool = trait.equals(a, b)

operator prefix - {
   precedence: 11,
   trait: Neg<T>,
} (a: T) -> T = trait.neg(a)
```

Binary-op traits are the fully general `Op<A, B, R>` — two operand types and a
result, each named independently (owner decision, 2026-07-10). Comparison and
equality traits (`Ord`/`Equals`) bind `<T> -> Bool` — **homogeneous**: you do not
order or equate across types (the strict-in boundary, `plan_traits.md` §1a), so the
operands are one type and the result is nailed to `Bool`; unary ops bind `<T>`.
There is **no
`?`/`Try` operator** — error handling is an explicit `match` on the `or`-union, not
a postfix sigil (owner decision, 2026-07-11: `?` "muddies the code and makes it look
like Rust; we do not need it in an explicit language").

- **`operator <fixity> <symbol> { … } (params) -> Ret = body`.** Everything is
  manifest in one place: no compiler-side operator table, no hidden precedence.
- **`trait:` is a witness parameter**, referenced as `trait` in the body — the
  operator is generic over the operand types for which the trait has an impl, and
  the body is `trait.method(...)`. Resolution picks the impl by the **operand pair
  `[A, B]`** (coherence keys on the ordered input positions; the result `R` is the
  pair's determined output — `plan_coherence.md` §1, `plan_traits.md` §2). Exactly
  one impl per pair, so `Time - Time -> TimeSpan` and `i8 + f32 -> f32` are ordinary
  rows, not special cases.
- **Every operator carries `precedence` only — there is no `associativity` field**
  (owner decision, 2026-07-11). `infix`, `prefix`, and `postfix` all declare just a
  precedence; writing `associativity:` (or `left`/`right`/`none`) is a declaration
  error.

## 2. Precedence — and why there is no associativity

- **`precedence`** is an integer; higher binds tighter (`*` at 10 binds before
  `+` at 9). The prelude owns the ladder for the built-in roster; user operators
  slot into the same numeric space. Precedence orders **different** operators, so
  `a + b * c` is `a + (b * c)` with no ambiguity and no associativity needed.
- **There is no associativity (owner decision, 2026-07-11).** Chaining two operators
  at the **same** precedence does not parse — the grouping must be written with
  parentheses: `a + b + c` is a parse error, `(a + b) + c` is not. This holds for
  **every** operator (`+`, `&&`, `==`, `<`, …), not just relational ones. Associativity
  is mathematical reasoning about whether `(a·b)·c == a·(b·c)`; it would matter only
  to a compiler that reassociates for memoization — a separate analysis — and is
  never a property the surface language spells. This is CkLang's no-ambiguity stance,
  now universal: grouping not forced by precedence must be forced by the programmer.
  `a == b == c` (with `==` at `none`) does not parse; `(a == b) == c` does.

## 3. The desugar — one law, Primitive and POD alike

`a + b` where `a : A`, `b : B`:

1. the parser, climbing by the declared precedence, forms the application of the
   `infix +` operator to `a` and `b`;
2. it desugars to the operator's body, `Add::add(a, b)`;
3. resolution selects the unique `impl Add<A, B, R>` by the operand pair `[A, B]`
   (coherence), which also fixes the result type `R`;
4. for `[i64, i64]` that impl's body is `Floor.iadd(a, b)` → `intrinsic.iadd`;
   for `[Money<USD>, Money<USD>]` it is the user's CkLang body; for the
   heterogeneous `[i8, f32]` it explicitly coerces (`a::f32`) and delegates to the
   `[f32, f32]` impl (§3a).

The Primitive case and the POD case travel the **identical** path; the only
difference is how deep the impl body is. No `match` on `Int`, no
direct-instruction shortcut in the compiler.

## 3a. The bound is the trait — the valid operand set is emergent, never enumerated

The `trait:` field **is** the operator's bound. `trait: Add<A, B, R>` reads *"for
any operand pair `[A, B]` for which an `impl Add<A, B, R>` exists"* — and that set
is defined in exactly **one** place, the impls in `Prelude.ck`/`Types.ck`, and read
nowhere else. The operator is deliberately blind to which concrete pairs those are;
it delegates. Add `impl Add<i128, i128, i128>` and `+` works on `i128` with **no
edit to the operator**. This is the whole payoff of the indirection, and it is a law:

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
  `Add<String, String, ?>`** (no such impl), the same failure any trait call gives
  when no impl matches. `String` reaches `++` (`Concat`), never `+`. Delete
  `impl Add<i64, i64, i64>` and `1 + 2` fails the same way — the operator did not
  change; its domain did.

- **Strict-in is preserved by WHERE the coercion is written, not by forbidding
  heterogeneous operands.** The operand types `A` and `B` are independent, so a
  cross-type pair *can* resolve — but only if an impl for that exact pair was
  **written**, and that impl coerces its narrow operand with an **explicit
  turbofish** and delegates:

  ```ck
  impl Add<i8, f32, f32> { fn add(a: i8, b: f32) -> f32 = Add<f32, f32, f32>::add(a::f32, b) }
  ```

  The widening `a::f32` is the §1b coercion surface, **written out** — so the
  operator/call site still coerces *nothing* implicitly (plan_values_02 §1a holds:
  no value is silently reshaped; the reshape lives inside the impl, visible). A pair
  with **no** written impl is an ordinary **unresolved `Add<A, B, ?>`** — not a
  silent widen and not a bespoke "strict-in" error. Which cross-pairs are blessed
  (the numeric **promotion lattice** — same-sign integer widenings + int→float;
  mixed-sign stays explicit) is the owner's ratifiable set, authored per-pair the
  same way; the operator and the compiler learn it only from the impls that exist.

## 4. `&&` / `||` — declared operators with an `if` body

`&&` and `||` are ordinary declared operators (`Operators.ck`), like `+` or `==`.
The one detail that sets them apart: they take **no `trait:` witness** — they are
`Bool`-specific, not generic — so their body is written directly as an `if` rather
than a `trait.method` call: `a && b = if a then b else false`, `a || b = if a then
true else b`. Short-circuit needs no special mechanism: an `if` evaluates only its
taken branch, so the RHS runs only when reached. They lower like any `if` (a
`Branch` + merge block) — there is **no** `hir::BinOp::And`/`Or` and **no** arch-test
exception. (`!` is likewise an ordinary declared `prefix` operator.)

## 5. What dies, and what the parser becomes

- **Dies:** the compiler's hard-coded operator parsing/precedence and the
  `binop_lower` `BinOp`-match arms (`plan_traits.md` §5). After this slice **no
  `BinOp` remains** — `&&`/`||` are declared operators whose `if` body lowers like
  any `if` (§4), so even `AndAnd`/`OrOr` die.
- **Becomes:** the parser is a **generic precedence-climbing engine** driven by a
  `Operators.ck`-derived operator table (symbol → fixity, precedence, trait method —
  no associativity) — settled and threaded exactly as the literal-claim table is in
  `plan_literals.md`, and as `VariantTags` / `IntrinsicTargets` are settled from
  the interner today. Rust holds the mechanism (precedence climbing); CkLang holds
  the content (which symbols, how they bind, what they mean).

## 6. The arch-tests (mandatory, error-level)

In `ck_driver/tests/architecture/main.rs`, error-level:

1. **The parser contains no hard-coded operator symbol or precedence**, and
   `ck_lower` contains **no `hir::BinOp` arm** — arithmetic/comparison/bitwise reach
   machine code through a resolved trait impl, and `&&`/`||` through an `if` (§4),
   with no allow-listed exception. A precedence literal or a `"+" =>`-style symbol
   match in the parser, or a resurrected `BinOp::Add =>` in `binop_lower.rs`, is a
   build failure — the operator table lives in the prelude or the check fails.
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
| `i32 + i32` | `impl Add<i32, i32, i32>` | `Floor.iadd` | signed add |
| `u32 + u32` | `impl Add<u32, u32, u32>` | `Floor.iadd` | **sign-blind — same leaf as signed** |
| `f64 + f64` | `impl Add<f64, f64, f64>` | `Floor.fadd` | float family |
| `i8 + f32` | `impl Add<i8, f32, f32>` | `Floor.fadd` (after `i8→f32`) | **heterogeneous — the pair key, explicit coerce-and-delegate** |
| `i32 / i32` | `impl Div<i32, i32, i32>` | `Floor.sdiv` | signed → sdiv |
| `u32 / u32` | `impl Div<u32, u32, u32>` | `Floor.udiv` | **the split — different leaf, same trait** |
| `i32 < i32` | `impl Ord<i32>` | `Floor.slt` | signed compare |
| `u32 < u32` | `impl Ord<u32>` | `Floor.ult` | unsigned compare |
| `i32 >> n` / `u32 >> n` | `Shr<i32,i32,i32>` / `Shr<u32,u32,u32>` | `Floor.sshr` / `Floor.ushr` | arithmetic vs logical shift |
| `a ^ b` (`i32`) | `impl BitXor<i32, i32, i32>` | `Floor.bxor` | `^` is bitwise xor (now declared, precedence 3) |

**Negative — a specific diagnostic, never a silent accept:**

| expr | must fail with | because |
|---|---|---|
| `"a" + "b"` | unresolved-impl error (no `Add<String, String, ?>`) | String is not `Add`; use `++` (`Concat`) |
| `u32 + i32` | unresolved-impl error (no blessed cross-sign pair) | mixed-sign is not in the promotion lattice; explicit `a::i32 + b` required (§3a) |
| `3.0 % 2.0` | unresolved-impl error (no `Rem<f64, f64, ?>`) | `%` is integer-only (no float remainder leaf) |
| `a == b == c` | parse error, parentheses required | no associativity — same-precedence chain needs `()` (§2) |
| `a < b < c` | parse error, parentheses required | no associativity — same-precedence chain needs `()` (§2) |
| `a + b + c` | parse error, parentheses required | no associativity is universal, not just relational (§2) |
| *(delete the `+` declaration)* | `+` becomes a lex/parse error | the language declares its own syntax (§0) — a property gate |

Each positive row asserts the **exact `Floor` leaf** reached (lowering-inspection
or an exact-value runtime chain), so a mis-selection (`udiv` where `sdiv` was due)
is caught, not just "it compiled." Each negative row asserts the **specific error**
(its `E####` assigned when the traits/operators slices land), so a regression that
starts *accepting* a forbidden form is a red build. The delete-a-declaration row is
the direct test of §0's "remove the declaration and the symbol is a lex error"
claim — it is the proof the compiler holds no built-in operator.
