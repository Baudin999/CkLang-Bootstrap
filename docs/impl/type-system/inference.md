# Inference

CkLang infers types **locally and bidirectionally only** — never across a function signature (locked 2026-05-27). Every parameter and every return type is already mandatory ([00_why.md](../../00_why.md)), so the checker never has to *discover* a function's type; it only fills the gaps *inside* a body where an annotation would be noise. This is the AI-first and Go-speed commitments at the inference level: a function's signature is complete context for the AI without reading its body, and the body checks against a known frame in one local pass — per-function and parallelizable, with no whole-program constraint graph.

## Two modes

The checker walks each expression in one of two modes, the standard bidirectional split:

- **Synthesis** (`expr ⇒ Ty`) — "what type does this expression produce?" Used where no expected type is in hand: a `let` with no annotation, the scrutinee of a `match`, the receiver of a `.` call.
- **Checking** (`expr ⇐ Ty`) — "does this expression have the type the context demands?" Used where an expected type is known: an argument against its parameter type, a `let` RHS against its annotation, a function body against its declared return type, a union member against its union.

The two are tied by one rule: to check `expr ⇐ T`, synthesize `expr ⇒ S` and require [`assignable(S, T)`](type-representation.md#the-assignability-relation) — except for the few forms below, which are checked *directly* against `T` because their own type cannot be synthesized without it.

**Lambdas synthesize.** Because [lambda parameters are annotated](../../syntax.md#lambda-syntax), never inferred (locked 2026-05-27), a lambda has a fully-known type from its own text: `(x: Int) => x * 2` synthesizes `Fn(Int) -> Int` — parameter types from the annotations, return type from the body. A lambda therefore needs no expected type to type, and `let f = (x: Int) => x * 2;` is legal in a bare synthesis position. In a checking position (`expr ⇐ Fn(Int) -> Bool`) the synthesized type is compared by [assignability](type-representation.md#the-assignability-relation) like any other. This is the AI-first rule — every parameter carries its type — applied uniformly to lambdas; it also removes the one place a checker would otherwise need an expected type to recover an unannotated binder.

## What is inferred

Exactly three things. The list is closed; anything not on it — including a lambda parameter type — requires an annotation or is an error.

1. **`let` right-hand sides.** `let x = expr;` synthesizes `expr`'s type and binds it. `let x: T = expr;` checks `expr ⇐ T`. There is no `let x: T;` form ([syntax.md](../../syntax.md#statements)).
2. **Generic type arguments.** See [below](#generic-arguments) — inferred from the expected type and from argument types, or pinned explicitly with turbofish.
3. **Empty-literal element types.** `[]` and an empty `Map` literal take their element type from the expected type ([syntax.md](../../syntax.md#list-patterns): "`[]` … its element type is inferred from context"). `let xs: List<Int> = [];` makes `[]` a `List<Int>`; `[]` in a synthesis position with no expected element type is an error.

Lambda parameter types are **not** on this list: they are written, not inferred.

## The boundary: never across a signature

The checker **never** infers:

- A function's parameter types — mandatory, always written.
- A function's return type — mandatory, always written. (A private-fn return-inference extension was [considered and rejected](README.md): it would make a function's type depend on a whole-body pass and break "the signature is complete context.")
- An effect row — that is the [effect-graph stage](../../effect-rows.md), and rows are likewise local and explicit-at-the-signature.

Because nothing crosses the signature, each function body type-checks against a fully-known frame (its parameter types in, its return type as the body's expected type) independent of every other body. The unit of checking is the function; the order is irrelevant; the work parallelizes.

## Generic arguments

Generic arguments are resolved per call site, in checking mode, from two sources — with **no guessing** when neither pins them.

```
fn map<A, B>(xs: List<A>, f: Fn(A) -> B) -> List<B>
```

- **From argument types.** `map(nums, doubler)` where `nums: List<Int>` and `doubler: Fn(Int) -> String` unifies `A = Int`, `B = String` by matching the argument types against the parameter types. This is local first-order matching against already-known argument types — not Hindley-Milner global unification.
- **From the expected return type.** In `let ys: List<Bool> = map(nums, p);`, `B = Bool` comes from the expected type, which then *checks* `p ⇐ Fn(Int) -> Bool`. Expected-type information flows inward (the bidirectional win).
- **Explicit pin — turbofish.** `parse_all::<Int>(input)` and `List::<String>::new()` pin the arguments directly ([syntax.md](../../syntax.md#disambiguating--from-comparison)). Required wherever the two sources above leave an argument undetermined.

### Payload-free variants and the expected union

The [tagging model](type-representation.md#payload-free-variants-carry-no-type-argument) makes one inference case especially clean. A payload-free variant carries no type argument, so its `T` is *only* ever pinned by the expected type:

```
let m: Maybe<Int> = Maybe::None;   // T = Int from the expected union; None itself is T-free
let k             = Maybe::None;   // k : Maybe::None — synthesis, no T to infer, fine

fn first<T>(xs: List<T>) -> Maybe<T> { ... }
let r = first(nums);               // T = Int from the argument List<Int>; r : Maybe<Int>
```

The only error case is a payload-free variant used where the expected union's argument is still open and nothing else pins it — e.g. `let x = Maybe::None; use_as_maybe_of_anything(x);` with no further constraint. That is a "cannot determine type argument" diagnostic, the same shape as an unpinnable turbofish, not a silent default.

## Why no inference engine

A reader expecting a unification engine will not find one. The combination this design deliberately avoids — global type inference *plus* subtyping — is the known-hard one (subtyping breaks the principal-type property HM relies on). CkLang sidesteps it on both axes at once: [no general subtyping](type-representation.md#the-assignability-relation) (so assignability is a lookup, not a constraint to solve) and [no cross-signature inference](#the-boundary-never-across-a-signature) (so there is no global constraint set). What remains — local checking, first-order argument matching for generics, expected-type propagation — is linear in the body and needs no fixpoint. That is the whole point of keeping both halves small.
