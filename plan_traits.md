# plan_traits.md — the operator-trait tier: `+` is `Add`, and nothing is special

This settles the **operator-trait tier** the value law leans on. It draws one
line and refuses the other: there is a **direct-to-instruction** tier (the closed
`Primitive` set) and a **via-trait** tier (user PODs) — but they are the *same
law*. Every operator is a trait method. The Primitives are not a second
mechanism; they are **pre-claimed** impls whose bodies happen to call a `Floor.*`
intrinsic. The compiler invents no method and adds no leaf.

Depends on: **intrinsics** (`plan_intrinsics.md`) — the trait impls for
Primitives call the scalar-ISA leaves it establishes; the **resolution model**
(`plan_coherence.md`) — coherence is the one *many-bodies-one-name* mechanism, and
this tier's dispatch is the **static, compile-time, vtable-free** dispatch defined
there (never generic flattening); and the **parameter model**
(`plan_parameters.md`) — `Concat`'s size arithmetic and `Sized` rest on the named
lowercase parameter (type-slot + value-field) it settles. Consumed by: **operators**
(`plan_operators.md`) — which binds `+`/`*`/… to these methods.

It is not a log. It is the set of rules the code must obey, stated once.

## 0. The one principle — one law, no primitive exception

`a + b` is `Add::add(a, b)` for **everything**. There is no "arithmetic is
built-in, traits are for user types" split. Instead:

- **Primitives** (the width scalars `i8`…`i64` / `u8`…`u64` / `f32` / `f64`) have
  **pre-claimed** impls — `impl Add<i64, i64, i64>` exists in the prelude, and its
  body is a single `Floor::iadd` call. "Direct-to-instruction" is just this impl being
  one instruction deep and aggressively inlined; it is not a different dispatch path.
  (`Int` is `type Int = i64` sugar and `Float` is `f64` sugar — learner-facing
  aliases declared in `Types.ck`, **not** distinct types, so `1 + 1` resolves
  straight to `impl Add<i64, i64, i64>`; there is no separate `impl Add<Int>` to write.)
- **User PODs** (`Money`, `Length`, a `newtype`) write their own `impl Add<...>`
  in CkLang, over the floor or over other traits.

Both are trait impls. The only difference is who wrote the body and how short it
is. This is the `String` lesson (`CLAUDE.md`) applied to behavior: a Primitive is
**not bespoke**, it is a type whose trait impls the prelude pre-supplies.

## 1. The roster

Declared in the prelude, in CkLang. Each is an ordinary `trait`; none is known to
the compiler by name.

| trait | method(s) | Primitive impls | notes |
|---|---|---|---|
| `Add<A,B,R>` | `add(a: A, b: B) -> R` | width scalars, same-type → `Floor::iadd`/`fadd` | `+` |
| `Sub<A,B,R>` | `sub(a: A, b: B) -> R` | width scalars, same-type → `Floor::isub`/`fsub` | `-` (infix) |
| `Mul<A,B,R>` | `mul(a: A, b: B) -> R` | width scalars, same-type → `Floor::imul`/`fmul` | `*` |
| `Div<A,B,R>` | `div(a: A, b: B) -> R` | signed → `Floor::sdiv`, unsigned → `Floor::udiv`, float → `Floor::fdiv` | `/` |
| `Rem<A,B,R>` | `rem(a: A, b: B) -> R` | signed → `Floor::srem`, unsigned → `Floor::urem` | `%`; **integer-only** (no float `%`) |
| `Ord<T>` | `lt` / `le` / `gt` / `ge` `-> Bool` | signed → `Floor::slt`…, unsigned → `Floor::ult`…, float → `Floor::flt`… | `<` `<=` `>` `>=`; **homogeneous** |
| `Equals<T>` | `equals(a,b) -> Bool` | int-repr widths incl. `Char` / `Bool` / `bit` → `Floor::ieq`, float → `Floor::feq` | `==` `!=`; **homogeneous**; the trait is **`Equals`**, never `Eq` |
| `BitAnd`/`BitOr`/`BitXor` `<A,B,R>` | `band`/`bor`/`bxor(a: A, b: B) -> R` | int/`bit` → `Floor::band`/`bor`/`bxor` | `&` `\|` `^` |
| `Shl<A,B,R>` / `Shr<A,B,R>` | `shl`/`shr(a: A, n: B) -> R` | `Floor::ishl`; `>>` splits `Floor::sshr`/`ushr` | `<<` `>>` |
| `Neg<T>` | `neg(a) -> T` | int → `Floor::ineg`, float → `Floor::fneg` | prefix `-`; **unary** |
| `BitNot<T>` | `bnot(a) -> T` | int/`bit` → `Floor::bnot` | `~`; **unary** |
| `Not<T>` | `not(a) -> T` | `Bool` → `Floor::ieq(a, false)` | `!`; **unary** logical NOT |
| `Concat<A,B,R>` | `concat(a: A, b: B) -> R` | `String`, `List<E,N>` — one impl per family, generic over the size **parameter** with the result computed (`Concat<String<sa>, String<sb>, String<sa + sb>>`, `plan_parameters.md` §4–5, OQ#25) | `++`; **not** `Add` |
| `Convert<T,U>` | `into(x) -> U` | none | unit/currency; explicit, never implicit (`plan_values_02` §4b) |
| `Pow<A,B,R>` | `pow(a: A, b: B) -> R` | width scalars | `pow`; a "not-root operation" (`plan_values_02` §4b) |
| `Show<T>` | `show(x) -> String` | `Int` → CkLang itoa over `Floor::sdiv`/`srem`; `f32`/`f64` → dtoa to a precision const; `Bool`/`Char`/`String` direct | value → text (§7); **absorbed from the retired `plan_show.md`**; not auto-derived; no compiler formatter |

Two roster facts are load-bearing:

- **`Equals`, not `Eq`.** The behavior trait is `Equals` (the real-word name);
  `Eq` is not a CkLang trait.
- **`Concat` is its own trait, on `String` *and* `List`.** String `++` and list
  `++` are the *same* trait method with two impls — both written in CkLang over
  the `Alloc`/`Floor` memory ops. String is not `Add`; the `is_string_typed` arm in
  `binop_lower.rs:52` (which special-cased `+` on strings) **dies** — String
  never touched `Add` in the first place.

## 1a. Binary-op traits are `Op<A, B, R>` — two operand types, one output (owner, 2026-07-10)

Every **binary-op** trait takes **two operand types and a distinct result**:
`Add<A, B, R>`, `Sub`, `Mul`, `Div`, `Rem`, `Pow`, `Concat`, and the bitwise/shift
ops `BitAnd`/`BitOr`/`BitXor`/`Shl`/`Shr`. Every impl spells all three, **no `R = T`
default** (manifest typing — nothing hidden): `impl Add<i8, i8, i8> = Floor::iadd`,
`impl Add<i8, f32, f32>` (the numeric tower — coerces explicitly and delegates),
`impl Sub<Money<USD>, Money<USD>, Money<USD>>`, `impl Sub<Time, Time, TimeSpan>`,
`impl Add<DateTime, TimeSpan, DateTime>`. The **relational** traits `Ord`/`Equals`
stay `<T> -> Bool`, and the **unary** ops `Neg`/`BitNot`/`Not` stay `<T>`: you do not
order or equate across types (the strict-in boundary), so relational operands are
homogeneous and the result is always `Bool`.

**The receiver-position rule does not apply to binary-op traits (owner, 2026-07-17).**
The data-last method rule (E0730 — the parameter carrying the trait's subject type
must be last, so `x.method(y)` can insert `x` into that final slot) exists for
**method-call sugar**. It keeps guarding every trait reached by a dot call —
`Ord`, `Equals`, `Show`, the unary ops (one primary-typed parameter, already last).
A **multi-input operator trait** (`Add<A, B, R>` and the rest of the §1a family) is
**exempt**: it is reached only through its operator, whose desugar is positional and
left-to-right (`a + b` → `Add::add(a, b)`) — there is no receiver, so there is no
last-slot requirement. `fn add(a: A, b: B) -> R` is the lawful spelling, exactly as
authored. Mechanically: E0730 fires only for traits whose method has exactly one
primary-typed parameter; a trait with two-plus key-input positions is operator
territory and positional.

**The coherence key generalizes with it.** Today one impl per `(Trait, TypeId)`,
the `TypeId` being the single implementing type. A two-operand trait makes that
ambiguous — `Add<DateTime, DateTime, TimeSpan>` and `Add<DateTime, TimeSpan,
DateTime>` share a first arg. So the key becomes **`(TraitId, TypeArity)` →
`(ImplId, R)`**, where `TypeArity` is a **bounded ordered list of the input-position
`TypeId`s — max 6** (owner, 2026-07-10; the bounded-everything lock applied to the
coherence key, stored in a `2^k = 8` bucket). A param is a **key input** if it
appears in an operand/parameter position, an **output** if it appears only in the
result: so a relational/unary trait fills one slot, a binary-op trait the operand
*pair*, `Convert<From, To>` one slot (`From`; `To` is the output), an n-ary trait up
to six. `R` and every output param are **never in the key** — two impls with the
same inputs but a different output is E0709, an ambiguous result. A trait whose input
arity exceeds 6 is a compile error (arch-test, error-level). This stays **one hash
probe, no solver, no overlap ranking** (TY4's model holds); it is the `Convert<From,
To>` positional-`impl_type_args` mechanism, already built, generalized to the bounded
input tuple. The operator glyph layer is
**unchanged** — `operator + { trait: Add } (a, b) = Add.add(a, b)` still just calls
the method; the generality lives entirely in the trait + coherence, never the symbol.

**Fallout is verbosity + this one key change — nothing breaks.** Two consequences
to hold: (1) **no auto-commutativity** — `Money + Int` and `Int + Money` are
separate impls, spelled if both are wanted (consistent with the no-blanket stance);
(2) predicate bounds become `where Add<A, B, R>`, and the operator's generic
trait-witness (the unbuilt piece; law: `plan_operators.md`) carries the operand
*pair*, a `(A, B) → (Impl, R)` lookup rather than `T → Impl`. The strict-in boundary
bounds the impl count — scalar ops stay same-type (`i8 + i16` is a type error, not a
cross impl), so the set is small and deliberate.

The full resolution model this key lives in — coherence (this table) vs **flattening**
(closed-generic monomorphization, a different mechanism), and why the dispatch is
**compile-time / static with no vtable** — is `plan_coherence.md`.

## 2. The trait/impl model — reuse what exists

The trait machinery is already built and stays: `trait` declarations with fields
and methods (`docs/traits.md`), the **strict-orphan coherence** rule (exactly one
`impl` per `(Trait, Type)` — `docs/traits-and-dispatch.md`), and method-call
sugar `r.f(x) → Tr::f(r, x)` (TY5). Coherence is what makes the one-law model
sound: because there is exactly one `impl Add<i64, i64, i64>`, `a + b` on two
`i64`s is never ambiguous, and a user **cannot** write a second one to override the
pre-claimed impl. Dispatch is on the **operand types**, and coherence guarantees one
impl per operand tuple (§1a) — not open overloading but a closed, unique-per-key
resolution, still no turbofish needed (locked 2026-06-01, TY5).

**One honest gap — now split across two slices.** "Reuse what exists" held for
*nominal* receivers but **not** for Primitives: the coherence table skipped any
`impl` whose subject was a Primitive / `String` / `EmptyString`. **Slice 2 closes
that** — the scalar leaves become declared `newtype`s, so `impl Add<i8, i8, i8>` is
an ordinary `Ty::Nominal` subject and registers a row with no subject-key change
(`slice_primitives.md`). What remains for *this* tier is the **arity** widening of
§1a: the key carries the operand *pair* for binary-op traits. Neither is a per-type
arm; both are generic. Do not read §2 as "nothing to build."

**`= expr` method bodies are legal inside `impl` and `trait` (owner, 2026-07-17).**
A method body is a fn body; the two spellings free fns already have —
`fn f(…) -> T = expr` and `fn f(…) -> T { … }` — are both legal in impl/trait
position, by **unifying fn-body parsing** (one production, not a special impl-side
restriction). `= intrinsic.<op>` remains Floor.ck-only, unchanged. The impl bodies
below are spelled exactly as they land.

```ck
trait Add<A, B, R> {
   fn add(a: A, b: B) -> R
}

// pre-claimed, in the prelude — body is one floor intrinsic, no compiler arm:
impl Add<i64, i64, i64> { fn add(a: i64, b: i64) -> i64 = Floor::iadd(a, b) }
impl Add<f64, f64, f64> { fn add(a: f64, b: f64) -> f64 = Floor::fadd(a, b) }

// user PODs — ordinary CkLang, same-type and cross-type, over the same trait:
impl Add<Money<USD>, Money<USD>, Money<USD>> { fn add(a: Money<USD>, b: Money<USD>) -> Money<USD> = Money(Floor::iadd(a.value, b.value)) }
impl Add<DateTime, TimeSpan, DateTime>       { fn add(a: DateTime, b: TimeSpan) -> DateTime = DateTime(Floor::iadd(a.value, b.value)) }
```

## 3. `Concat` and `Equals` — the two that unwind compiler special-casing

- **`Concat`** replaces `lower_string_concat`. `String ++ String` and
  `List ++ List` are `Concat::concat` impls in CkLang over `Alloc.read`/`write`
  (i.e. `Floor::load`/`store`) — a copy into a freshly-bounded region, sized at compile time by the
  `(position, length)` law of `plan_values_02` §4 (widths fold to `iconst`, not a
  `size_of` leaf). The compiler stops knowing
  that `+` on a String means concat, because `+` on a String is a **type error**
  (String is not `Add`); the programmer writes `++`.
- **`Equals`** replaces the `BinOp::Eq | Ne` payload-rejection arm
  (`binop_lower.rs:58`). Structural equality is `Equals::equals`, an impl per
  type; the "mixed-union `==` compares frame pointers" hazard the arm guarded
  against is gone, because there is no compiler-level `==` — only the trait
  method, which each type defines correctly or not at all.

## 4. The direct/via-trait line, stated exactly

The line the value law (`plan_values_02` §4b) asked for is **not** a dispatch
split; it is a **body-origin** split:

- **Direct-to-instruction** = a Primitive impl whose body is a single `Floor.*`
  intrinsic. It inlines to one machine op. It is still an `impl`.
- **Via-trait** = every other impl, whose body is CkLang (possibly calling other
  traits, possibly the floor). It is the same `impl`.

There is no `match primitive` anywhere. Selection is on the resolved
`(Trait, Type)` impl, which coherence guarantees is unique — exactly the
generic path traits already use.

## 5. What dies in the compiler (in the operators slice, landing here)

The trait impls are the **destination**; the `binop_lower` arms are removed when
`plan_operators.md` redirects the symbols onto them. Listed here so the target is
unambiguous:

- `lower_string_concat` + the `is_string_typed` guard (`binop_lower.rs:52`) →
  `Concat`.
- the `BinOp::Eq | Ne` payload-rejection arm (`:58`) → `Equals`.
- the whole `scalar_binop` / `folded` match (`:195–230`) mapping
  `BinOp → ScalarBinOp` → the `operator` decls + Primitive impls over
  `Floor.*`.
- the `is_int_typed` / `is_scalar_typed` / `distinct_scalar_cmp_ty` helpers —
  the compiler no longer inspects operand types to pick an op; it resolves an
  impl.

## 6. The arch-test (mandatory, error-level)

In `ck_driver/tests/architecture/main.rs`, error-level: **no operator lowers by a
`match` on `BinOp` in `ck_lower`.** After this tier, `+` `-` `*` `/` `<` `==`
`++` reach machine code only through a resolved trait impl, and `&&`/`||` through
an `if` (they are declared operators with an `if` body, not a `BinOp` — see
`plan_operators.md` §4). A surviving `hir::BinOp::Add =>` arm in `binop_lower.rs`
is a build failure.

## 7. `Show` — the retired `plan_show.md` ladder, absorbed

`Show::show(x) -> String` is an ordinary declared trait (`docs/traits.md` —
`trait Show<T> { fn show(t: T) -> String }`, canonical call `Show::show(x)`),
resolved by the same `(Trait, Type)` dispatch as every row above. `plan_show.md` is
**retired**; its ladder lives here, because `Show` is not special — it is a trait
like `Equals` or `Concat`.

The lean law (unchanged): **no Rust formatter, no `Int::show` intrinsic, no codegen
arm that names a type; `Show` is not auto-derived** (formatting choices matter —
explicit `impl` per type). Numeric `show` is **CkLang** — digit extraction over the
`Alloc` arena / `Floor` ops (and `Bytes`), producing a `String` value.

The impls, in landing order (each a Prelude/stdlib `impl`, none `= intrinsic`):

- **`impl Show<Int>`** — CkLang itoa: extract digits via `n % 10` / `n / 10` into a
  `while<20>` scratch (an `i64` is ≤ 20 digits — the bound is the type width),
  handle sign and `0`, reverse into an arena region, return a `String` value.
- **`impl Show<Bool>`** (`"true"`/`"false"`), **`impl Show<Char>`**,
  **`impl Show<String>`** (identity).
- **`impl Show<f64>` / `impl Show<f32>`** — dtoa to a **precision supplied to the
  show operation as a compile-time constant** (owner, 2026-07-09 — a float carries
  no precision; there is no `f64<precision:N>` type). Integer part via itoa, then
  exactly `N` fractional digits in a `while<N>` whose bound *is* that const,
  half-even rounded at the last place. No shortest-round-trip search — the digit
  count is given.
- **Wire into `Log` / the meta stream** — `Log::info("count=" ++ count.show())`
  runs end to end; `MetaEvent` value fields reuse the same trait, no parallel path.

**Not a `Show` concern — the integer `/` and `%` it needs.** itoa needs `n / 10`
and `n % 10`. Those are the `Div` operator (this roster) reaching `Floor::sdiv` /
`Floor::srem`, with **divide/remainder-by-zero a real `Panic::raise` at the site**
(`trap`-not-catch), never UB. That lowering is owned by the operators / intrinsics
slices, not by `Show`.
