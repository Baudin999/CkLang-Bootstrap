# TY3 — Generics & instantiation

**Status:** ⬜ design locked; not started. Depends on [TY2](TY2-bidirectional-core.md) (the bidirectional walk this slice extends). Crate: [`ck_types`](../../../src/rust/crates/ck_types/src/lib.rs). Design keystone: [inference.md · Generic arguments](inference.md#generic-arguments) and [type-representation.md · `data` is tagging](type-representation.md#data-is-tagging-not-a-subtype-lattice).

TY3 grows the [TY2 frame](TY2-bidirectional-core.md) to type calls of generic functions and references to payload-free variants, by adding type-variable instantiation. It is the slice that makes `map(nums, doubler)` and `let m: Maybe<Int> = Maybe::None` type-check. Per the keystone, instantiation is **local, first-order, no Hindley-Milner** — the combination of [no general subtyping](type-representation.md#the-assignability-relation) and [no cross-signature inference](inference.md#the-boundary-never-across-a-signature) leaves nothing to a fixpoint engine.

## Goal

1. **Lift generic signatures.** A `fn map<A, B>(xs: List<A>, f: Fn(A) -> B) -> List<B>` lifts to a `Fn(…) -> …` whose param and return types contain `Ty::Var(A)` / `Ty::Var(B)` — the [TypeVarId allocator](../../../src/rust/crates/ck_types/src/lib.rs) TY1 stood up, used per-signature.
2. **Per-call-site instantiation.** At a `Call { callee, args }` whose callee is generic, allocate fresh `TypeVarId`s for each type parameter, **collect bindings** from two sources ([inference.md](inference.md#generic-arguments)):
   - **From the expected return type** (the checking-position case): if a `let r: List<Bool> = map(nums, p);`, then `B = Bool` before any argument is walked.
   - **From argument types**: each argument is checked `⇐ params[i]` (with the params containing `Var`s); the check accumulates bindings as it descends (a `List<A>` parameter against a `List<Int>` argument binds `A = Int`).
3. **Turbofish — the explicit pin.** A `parse_all::<Int>(xs)` or `List::<String>::new()` ([syntax.md](../../syntax.md#disambiguating--from-comparison)) pre-fills the binding map positionally before the two sources run.
4. **Payload-free variant flow.** A `Ref` whose `Resolution` names a payload-free variant tag (`Maybe::None`) synthesizes the non-generic record `Maybe::None` ([type-representation.md](type-representation.md#payload-free-variants-carry-no-type-argument)); the `T` of `Maybe<T>` is pinned by the *expected* union at the use site, via the standard tag-membership case-2 of [`assignable`](type-representation.md#the-assignability-relation).
5. **Diagnose unpinnable variables.** If after walking the call site a `Var` has no binding, fire **E0706 cannot determine type argument**, naming the variable and citing the call.
6. **Diagnose conflicting bindings.** If two sources pin the same `Var` to mutually-unassignable concrete types, fire **E0707 conflicting type-argument bindings**, citing both sources.
7. **Intern instantiations.** A `Maybe<Int>` produced at two call sites is one `Ty` (one `Nominal { id: Maybe, args: [Int] }`). The interner backs the [open sub-question on recursive instantiation](type-representation.md#open-sub-questions) — keyed on `(TypeId, args)`, with `args` already normalized.

## Gating fixture

The three from the cascade table:

- `let m: Maybe<Int> = Maybe::None;` — `Maybe::None` is the non-generic record; `T = Int` from the expected union; the side-table records `Maybe<Int>` against the let-binding and `Maybe::None` against the literal.
- `let r = parse_all::<Int>(xs);` — the turbofish pins `T = Int` directly; the call's return synthesizes `List<Int>` and `r` binds to that.
- `let r = make_pair("a", 1);` for `fn make_pair<A, B>(a: A, b: B) -> Pair<A, B>` — `A = String`, `B = Int` from the arguments; no expected return; `r : Pair<String, Int>`.
- An error case: `let m = Maybe::None;` (no annotation, no further use) and then `consume_anything(m)` (no further constraint either) fires **E0706** at the variant reference.
- An error case: `let r: List<Int> = map(nums, p);` where `nums: List<String>` fires **E0707** at the call, citing both the `String` (from `nums`) and `Int` (from the expected `List<Int>`).

Goldens: `payload_free_variant.cktest`, `turbofish_pin.cktest`, `infer_from_args.cktest`, `unpinnable_variable.cktest`, `conflicting_bindings.cktest`.

## Scope

- **In:** generic signature lifting; per-call instantiation; turbofish; payload-free-variant flow into an expected union; the two new diagnostics; the instantiation interner.
- **Out:** `where`-bound predicates (TY4 — `T is Trait` is still a typing precondition TY3 ignores; the call types under the bound, the bound is checked at TY4); method-sugar (TY5); construction literals (TY6) — `Maybe::Some<Int>(1)` is a call of a generic record-tag constructor, so it falls in TY3, but `Box { val: 1 }` literal completeness is TY6.

## Design

### The unification is one-directional

Unlike Hindley-Milner, TY3 does *not* unify two unknowns. The bindings collected from arguments are **`Var` ↦ concrete `Ty`** (or `Var` ↦ `Var` only when the binding propagates one generic call's variable into another's, e.g., `map(map(xs, f), g)`). The collection is a single in-order walk; once a `Var` is bound, a second source that disagrees is **E0707**, not a unify-and-merge. This is the simplification [inference.md · Why no inference engine](inference.md#why-no-inference-engine) describes; TY3 is its realization.

### Expected-return propagation runs first

[inference.md](inference.md#generic-arguments) names two sources. They are not symmetric in *use*: the expected return is consulted **first**, so payload-free variants like `Maybe::None` can resolve their `T` from the slot *before* the argument walk runs. If the expected return is unknown (synthesis position), only the argument-walk source contributes, and the standard E0706 applies if a variable remains unbound.

### Payload-free variant has no T to infer at its own site

A `Maybe::None` reference always synthesizes the non-generic record `Maybe::None`. The widening to `Maybe<T>` is exactly case 2 of [`assignable`](type-representation.md#the-assignability-relation), applied at the boundary where the value enters a union slot. TY3 has no special "tag membership" rule for these — case 2 already handles them. The only TY3-specific thing is the **diagnostic** when a `None` cannot reach any union (no expected union, no inference): that is E0706, surfaced *at the variant reference*, not at the let-binding, because the variable is the variant's, not the binding's.

### The instantiation interner

A `Nominal { id: Maybe, args: [Int] }` and another `Nominal { id: Maybe, args: [Int] }` produced at two sites must be **the same `Ty`** by [identity in case 1](type-representation.md#the-assignability-relation). The interner is keyed on `(TypeId, &[Ty])` with deep equality on the `args` slice; the resulting handle (`InstId`?) deduplicates. This is what makes the [type-representation open sub-question on recursive instantiation](type-representation.md#open-sub-questions) decidable — the cycle `Tree<Int>` references its own `Tree<Int>` via the same interner entry; recursion terminates because the entry pre-exists.

### Generic record-tag constructors are calls

`Maybe::Some<Int>(1)` resolves (via [N4](../resolution/N4-qualified-paths.md)) to a constructor `FnId` whose signature is `<T>(T) -> Maybe::Some<T>`. TY3 instantiates it the same way it instantiates any generic call. The completeness of the resulting record (every field supplied) is automatic for `data` variants (the arity is the variant's payload arity, checked by TY2's E0701), so TY6's literal-completeness check does not apply to variant constructions.

## What's open

- **`Var ↦ Var` bindings.** When does a generic call propagate its own variable into another generic call's variable rather than fixing a concrete `Ty`? Use case is nested `map(map(xs, f), g)`: the inner `map` binds its `B` to whatever `f`'s codomain is, and the outer's `A` then comes from that. **Locked (2026-05-28): a final pass over the binding map closes each `Var → Var` chain into its concrete endpoint; an unclosed chain ⇒ E0706.** The closure is single-pass and bounded by the binding-map size — cheap.
- **Partial turbofish.** `f::<_, String>(x)` — pin the second only? Or require all-or-nothing? **Locked (2026-05-28): all-or-nothing for v0.** The `_` slot is "infer from the other sources," which is exactly what the [expected-type + argument](inference.md#generic-arguments) inference already handles; adding partial turbofish as a third source duplicates the others and re-opens the [no Hindley-Milner](inference.md#why-no-inference-engine) door. Cost: a user who wants to pin one slot annotates the binding or restructures.
- **`E0707` vs. the case-1 `assignable` failure.** A conflicting binding is in some sense just "the expected `Var=Int` slot does not accept the `Var=String` argument" — i.e., a case-1 identity fail on the post-binding signature. Is the conflict a *distinct* diagnostic (E0707, "conflicting bindings, here and here") or the existing argument-mismatch (E0702 from TY2)? *Lean: distinct, because the error-quality wins from naming the *binding source* (the expected return, the argument site, the turbofish) instead of just the concrete type pair.*
- **Instantiation per-actor.** When TY3 lands together with [N7](../resolution/N7-actor-decl.md), a `receive<Ping>(msg) { … }` slot is a generic function with `Ping` already pinned in the slot header. The instantiation is therefore *fixed at the slot's declaration*, not at a call. Whether to interleave with TY3 or grow it as a thin slot-specific case is the surface — *lean: thin case, same instantiation machinery, just with an already-known binding.*
- **The recursive-instantiation cache key.** [type-representation.md · open](type-representation.md#open-sub-questions) names this; TY3 lands it. **Locked (2026-05-28): slice-equal over interned `Ty`s, keyed on `(TypeId, args)` where `args` is already canonical.** Gives O(1) compare after the first registration and makes the [recursive-type case](type-representation.md#open-sub-questions) terminate: a `Tree<Int>` referencing its own `Tree<Int>` finds the entry pre-existing in the interner, no infinite expansion.
- **Effect rows on generic calls.** A `fn fetch<R>(url: String) -> R effect Net` propagates the row at every instantiation. TY3 does not check the row (that is `ck_effects`), but it must keep the row attached to the instantiation so the effect pass reads the same handle. **Locked (2026-05-28): extend `Ty::Fn` with an effect-row slot now (carry-through only); actual row-checking stays in `ck_effects`.** Deferring the slot forces a later TY-stage retrofit on every `Ty::Fn` construction site; doing it now is one struct-field addition.
- **Existential closure over `Error`.** TY3 instantiates generics; [TY8](TY8-or-surface-and-panic-payloads.md) types the closed `Error` existential. If a generic call returns `T or SomeError`, does TY3 see the `or` and just produce the union (yes — TY1 normalization handles that), or does it interact with the closed-existential lookup? *Lean: TY3 sees a plain union; the existential machinery is TY8's, downstream.*

## Deferred to later slices

`where`-bound predicates (TY4) — TY3 instantiates but does not yet check `where T is Trait`. Method-sugar (TY5) — receiver-typed method resolution interacts with instantiation but lands later. Construction-literal completeness (TY6).
