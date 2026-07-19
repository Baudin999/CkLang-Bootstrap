# Inference

> **Frame.** Read [README · this is a manifest type system, not Hindley-Milner](README.md#read-this-first--this-is-a-manifest-type-system-not-hindley-milner) first. This doc spells out the small *synthesis* discipline that the manifest frame allows: every type either appears in the source or is computed bottom-up from the source. Nothing is pulled inward; nothing is unified globally.

The type system is **manifest**: every type is visible in the source ([README](README.md#the-property-the-type-system-exists-to-deliver)). Inference is the *algorithmic consequence* — what the checker does to honor that property without forcing the user to annotate the obvious. Every expression has one type, computed bottom-up from its own text. There is no checking-mode propagation, no bidirectional walk, no expected-type pulled inward from a surrounding context. The locked design (2026-05-28): the only direction in the walk is up. "Synthesis-only" is the *how*; "every type visible in the source" is the *why*.

This is the AI-first and Go-speed commitments at the inference level. A function's signature is complete context for the AI without reading its body, and the body checks against a known frame in one local pass — per-function, parallelizable, with no whole-program constraint graph. Every type the checker assigns is the *same* type a reader (human or AI) would assign by reading the expression in isolation — there is no "this expression has type T *because* the surrounding context said so" hiding in the walk.

## The one mode

The checker has one mode: **synthesis** (`expr ⇒ Ty`) — "what type does this expression have?" Used at every site, without exception.

The synth-then-assignable tie rule (the only check at every assignment / argument / return): synthesize `expr ⇒ S`, then require [`assignable(S, T)`](type-representation.md#the-assignability-relation) where `T` is the slot's declared type. The relation is the disjunction of four cases, all decidable by lookup — no fixpoint.

There is **no** `expr ⇐ T` mode. An expression that cannot synthesize its own type without context (a payload-free variant in an open slot, an empty list, a generic call) must use **turbofish** ([below](#turbofish-the-universal-explicit-pin)) at its own site to ascribe the type. The checker never reaches into the surrounding context to pin a type.

**Lambdas synthesize.** [Lambda parameters are annotated, never inferred](../../syntax.md#lambda-syntax) (locked 2026-05-27), so a lambda has a fully-known type from its own text: `(x: Int) => x + 1` synthesizes `Fn(Int) -> Int`. No surrounding context needed.

## What is inferred

Exactly one thing. The list is closed; everything else either synthesizes from its own text or requires a [turbofish](#turbofish-the-universal-explicit-pin).

1. **`let` right-hand sides.** `let x = expr;` synthesizes `expr`'s type and binds it. `let x: T = expr;` synthesizes `expr ⇒ S` and checks `assignable(S, T)`; if it holds, the binder gets type `T` (the annotation is *the* declared type, and downstream readers see the user's stated intent). There is no `let x: T;` form ([syntax.md](../../syntax.md#statements)).

> **Superseded (owner lock 2026-07-02, `plan.md` §5 / LC6).** This list used to
> carry a second entry — generic type arguments pinned by the structural match
> of argument types against parameter types. **Arguments never pin.**
> Instantiation sources are manifest only: the turbofish (`::<T>`, THE
> universal pin) or a declared type already in the syntax. A generic call with
> no turbofish is a hard **E0706** per parameter — the same rule
> `data`-constructor typing landed first (`ck_types::variant_ctor`), now
> uniform across every generic call. The E0707 conflicting-bindings diagnostic
> retired with the second source (one positional source cannot conflict).

Lambda parameter types are **not** inferred: they are written. Empty literals (`[]`) and payload-free variants (`Maybe::None`) are **not** inferred: they are explicitly pinned at their value site via turbofish, or they flow via [tag-membership](type-representation.md#the-assignability-relation) into a slot that already has a known type.

## The boundary: never across a signature

The checker **never** infers:

- A function's parameter types — mandatory, always written.
- A function's return type — mandatory, always written. (A private-fn return-inference extension was [considered and rejected](README.md): it would make a function's type depend on a whole-body pass and break "the signature is complete context.")
- An effect row — that is the [effect-graph stage](../../effect-rows.md), and rows are likewise local and explicit-at-the-signature.

Because nothing crosses the signature, each function body type-checks against a fully-known frame independent of every other body. The unit of checking is the function; the order is irrelevant; the work parallelizes.

## Generic arguments

Generic arguments are resolved per call site from exactly **one** source
(owner lock 2026-07-02, `plan.md` §5 / LC6 — arguments never pin):

```
fn map<A, B>(xs: List<A>, f: Fn(A) -> B) -> List<B>
```

1. **Turbofish — THE pin.** `map::<Int, String>(nums, doubler)`,
   `Maybe::None::<Int>`, `[]::<Int>` all pin the type argument(s) directly, and
   a bare scalar value pins its width the same way through the sibling
   letter-form coercion, `8::u8` (`plan_values_02.md` §1b — no angle brackets;
   a scalar has no type ARGUMENTS to bracket, only a target type to coerce
   into). Turbofish is **the universal explicit-pin syntax**
   ([below](#turbofish-the-universal-explicit-pin)). Inside a generic body the
   turbofish may name the caller's own binder (`inner::<T>(x)`) — a declared
   type already in the syntax, the symbolic pin the TY4b hypothesis-discharge
   reads.

There is no second source. **Argument types do not pin** — each argument is
synthesized and *checked* against the substituted parameter, never structurally
matched into the binding map (no backwards inference; the LC6 monomorphizer
stamps exactly what the turbofish spelled). **The surrounding context does not
contribute either.** If you write `let r: List<Bool> = map(nums, p);`, the LHS
annotation is *not* read by the call's instantiation pass. A parameter the
turbofish does not pin is a hard **E0706**.

### Payload-free variants flow via tag-membership, not inference

A payload-free variant `Maybe::None` synthesizes to the non-generic record type `Maybe::None` (T-free). It flows into a `Maybe<T>` slot via [case 2 of `assignable`](type-representation.md#the-assignability-relation) — tag membership — without anyone "inferring" `T`:

```
let m: Maybe<Int> = Maybe::None;
//      └────────┘   └─────────┘
//      LHS slot     RHS synth: Maybe::None
//                   assignable(Maybe::None, Maybe<Int>) — case 2, tag membership, true
```

The `T` is *never assigned to the value*. The value stays `Maybe::None`. The slot is `Maybe<Int>`. The assignability relation accepts the flow. No checking-mode propagation needed; no inference needed; just synthesis + a one-step lookup.

When the slot is generic-open — `let x = Maybe::None; use_anywhere(x);` where `use_anywhere`'s param is generic in `T` — the **E0706** "cannot determine type argument" diagnostic fires at the call. The fix is the call-site turbofish: `use_anywhere::<Int>(x)` (arguments never pin, so annotating `x` alone is not a source).

### Empty literals flow via tag-membership too

`let xs: List<Int> = [];` — the empty literal `[]` synthesizes (per its own spec — TY6) to a special "empty list" shape that flows into any `List<T>` via the same case-2 path. No inference; just membership. In a position where membership cannot determine the element type, the user writes `[]::<Int>` (turbofish at the literal site).

## Turbofish: the universal explicit pin

Turbofish (`::<T>` after a value or path segment) is the explicit-pin syntax for **type arguments** — a generic call, a variant reference, an empty collection literal. It works uniformly at every such site where the value's own text does not determine its type argument(s):

| Site | Form |
|---|---|
| Generic call | `parse::<Int>(s)`, `map::<Int, Bool>(xs, p)` (all-or-nothing — no `_` slots) |
| Variant reference | `Maybe::None::<Int>`, `Result::Err::<Int, String>(e)` |
| Empty list | `[]::<Int>` |
| Empty map | `{}::<String, Int>` (TY6) |

**A bare scalar value has no type arguments to bracket — only a target type to coerce into**, so it pins through the sibling **letter-form coercion** instead (`plan_values_02.md` §1b, landed as the parser's `CoercionExpr`/`::` postfix arm, distinct from the bracketed `Turbofish` CST node): `8::u8`, `42::i32`, `3.14::f32` — no angle brackets. The same `expr::T` letter form attaches to any postfix expression, not just a bare literal (`(a + b)::usize`, `f()::T`, `a.b::T`), and doubles as the generic reshape/re-bound coercion elsewhere in the type system (`plan_values_02.md` §5's ≤1-instruction coercion law) — it is not exclusive to numeric literals, just introduced here at its simplest site.

Both forms share one property — explicit, manifest, at the value site, never inferred from context — but they are **two distinct CST productions** (`Turbofish` vs `CoercionExpr`) with two distinct spellings; do not conflate them.

The CST node `Turbofish` (already in the parser, slice 24) attaches at the path segment / literal in every generic-argument position. The lift is uniform: turbofish provides the type arguments for the value's instantiation — since the 2026-07-02 lock, the *only* source for those.

**Sugar is deferred.** There is no `_type` suffix on numeric literals (`8_u8`). The letter-form coercion is the one syntax for a scalar's width. If a future ergonomics pass identifies a load-bearing case for shorter sugar, it lands then — not as anticipation.

## Why no inference engine

A reader expecting unification will not find one. The classic hard combination — global type inference + subtyping — is sidestepped on both axes:

- **No general subtyping** ([type-representation.md](type-representation.md#the-assignability-relation)): assignability is a four-case lookup, not a constraint.
- **No cross-signature inference** (above): there is no global constraint set.
- **No checking-mode propagation**: every expression synthesizes from its own text; the walker is one-direction.

What remains: local synthesis and turbofish pins for generics. Linear in the body. No fixpoint. No "expected type" parameter threaded through any walker. The reader of the source — human or AI — sees the same types the checker assigns, computed in the same order, from the same text — and the LC6 monomorphizer stamps exactly those types, deterministically.

That is the whole point of keeping every piece small.
