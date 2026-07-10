# plan_traits.md — the operator-trait tier: `+` is `Add`, and nothing is special

This settles the **operator-trait tier** the value law leans on. It draws one
line and refuses the other: there is a **direct-to-instruction** tier (the closed
`Primitive` set) and a **via-trait** tier (user PODs) — but they are the *same
law*. Every operator is a trait method. The Primitives are not a second
mechanism; they are **pre-claimed** impls whose bodies happen to call a `Floor.*`
intrinsic. The compiler invents no method and adds no leaf.

Depends on: **intrinsics** (`plan_intrinsics.md`) — the trait impls for
Primitives call the scalar-ISA leaves it establishes. Consumed by:
**operators** (`plan_operators.md`) — which binds `+`/`*`/… to these methods.

It is not a log. It is the set of rules the code must obey, stated once.

## 0. The one principle — one law, no primitive exception

`a + b` is `Add::add(a, b)` for **everything**. There is no "arithmetic is
built-in, traits are for user types" split. Instead:

- **Primitives** (`Int`, `F64`, the width scalars) have **pre-claimed** impls —
  `impl Add<Int>` exists in the prelude, and its body is a single `Floor.iadd`
  call. "Direct-to-instruction" is just this impl being one instruction deep and
  aggressively inlined; it is not a different dispatch path.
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
| `Add<T>` | `add(a,b) -> T` | `Int`, `F64` → `Floor.iadd` / `Floor.fadd` | `+` |
| `Sub<T>` | `sub(a,b) -> T` | `Int`, `F64` | `-` (infix) |
| `Mul<T>` | `mul(a,b) -> T` | `Int`, `F64` | `*` |
| `Div<T>` | `div(a,b) -> T` | `Int`, `F64` → `Floor.sdiv` / `Floor.fdiv` | `/` |
| `Ord<T>` | `lt` / `le` / `gt` / `ge` `-> Bool` | `Int`, `F64` → `Floor.ilt` … | `<` `<=` `>` `>=` |
| `Equals<T>` | `equals(a,b) -> Bool` | `Int`, `F64`, `Char`, `Bool` → `Floor.ieq` | `==` `!=`; the trait is **`Equals`**, never `Eq` |
| `Concat<T>` | `concat(a,b) -> T` | `String`, `List<E,N>` → CkLang over `Memory.*` | `++`; **not** `Add` |
| `Convert<T,U>` | `into(x) -> U` | none | unit/currency; explicit, never implicit (`plan_values_02` §4b) |
| `Pow<T>` | `pow(a,b) -> T` | `Int`, `F64` | `pow`; a "not-root operation" (`plan_values_02` §4b) |

Two roster facts are load-bearing:

- **`Equals`, not `Eq`.** The behavior trait is `Equals` (the real-word name);
  `Eq` is not a CkLang trait.
- **`Concat` is its own trait, on `String` *and* `List`.** String `++` and list
  `++` are the *same* trait method with two impls — both written in CkLang over
  the `Memory` ops. String is not `Add`; the `is_string_typed` arm in
  `binop_lower.rs:52` (which special-cased `+` on strings) **dies** — String
  never touched `Add` in the first place.

## 2. The trait/impl model — reuse what exists

The trait machinery is already built and stays: `trait` declarations with fields
and methods (`docs/traits.md`), the **strict-orphan coherence** rule (exactly one
`impl` per `(Trait, Type)` — `docs/traits-and-dispatch.md`), and method-call
sugar `r.f(x) → Tr::f(r, x)` (TY5). Coherence is what makes the one-law model
sound: because there is exactly one `impl Add<Int>`, `a + b` on two `Int`s is
never ambiguous, and a user **cannot** write a second `impl Add<Int>` to override
the pre-claimed one. No overloading, no turbofish needed — the receiver type
determines the impl (locked 2026-06-01, TY5).

```ck
trait Add<T> {
   fn add(a: T, b: T) -> T
}

// pre-claimed, in the prelude — body is one floor intrinsic, no compiler arm:
impl Add<Int> { fn add(a: Int, b: Int) -> Int = Floor.iadd(a, b) }
impl Add<F64> { fn add(a: F64, b: F64) -> F64 = Floor.fadd(a, b) }

// a user POD — ordinary CkLang, over the same trait:
impl Add<Money> { fn add(a: Money, b: Money) -> Money = Money(Floor.iadd(a.cents, b.cents)) }
```

## 3. `Concat` and `Equals` — the two that unwind compiler special-casing

- **`Concat`** replaces `lower_string_concat`. `String ++ String` and
  `List ++ List` are `Concat::concat` impls in CkLang over `Memory.load` /
  `store` / `size_of` — a copy into a freshly-bounded region, sized by the
  `(position, length)` law of `plan_values_02` §4. The compiler stops knowing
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
`++` reach machine code only through a resolved trait impl. A surviving
`hir::BinOp::Add =>` arm in `binop_lower.rs` (outside the `&&`/`||`
short-circuit, which is control flow, not an operator — see `plan_operators.md`
§4) is a build failure.
