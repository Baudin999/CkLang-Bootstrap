# TY3 — Generics & instantiation

**Status:** ✅ landed 2026-05-28 (turbofish reader at call sites + variant refs + value-site variant turbofish + numeric-literal turbofish + E0706 + E0708), then **narrowed 2026-07-02** by the owner's manifest-instantiation lock (below). The turbofish/E0706/E0708 cascade ships with goldens under [`tests/types/`](../../../tests/types/) (`args_never_pin`, `unpinnable_variable`, `turbofish_pin`, `payload_free_variant`, `variant_turbofish_pin`, `numeric_literal_turbofish`). Three items are deliberately **out of TY3** (decided 2026-05-29): empty-list / empty-map turbofish (blocked on [TY6](TY6-construction-and-projection.md) + a stdlib `List`/`Map` `TypeId`), the `Ty::Fn` effect-row carry-through slot (deferred to `ck_effects`, which has no producer for it yet), and the instantiation interner (an optimization with no current correctness need) — see [What's open](#whats-open). Depends on [TY2](TY2-synthesis-core.md) (the synthesis walk this slice extends). Crate: [`ck_types`](../../../src/rust/crates/ck_types/src/lib.rs). Design keystone: [inference.md · Generic arguments](inference.md#generic-arguments) and [type-representation.md · `data` is tagging](type-representation.md#data-is-tagging-not-a-subtype-lattice).

> **Superseded in part (owner lock 2026-07-02 — `plan.md` §5, enacted with the
> LC6 monomorphization slice).** TY3 as landed collected bindings from TWO
> sources: the turbofish, then a per-argument structural match. The lock
> removes the second source: **arguments never pin** — instantiation is
> manifest-only (the turbofish, or a declared type already in the syntax such
> as the caller's own binder named *in* a turbofish). A generic call the
> turbofish does not fully pin is a hard **E0706** per parameter, exactly the
> rule `data`-constructor typing (`ck_types::variant_ctor`) landed first. In
> consequence **E0707 (conflicting bindings) is retired** — one positional
> source cannot conflict with itself — along with the argument-collection
> machinery (`collect_from_match`, union-vs-union pairing, `Var → Var` chain
> closure, whose only producer was argument pinning). The goldens flipped:
> `infer_from_args`/`conflicting_bindings` became `args_never_pin` (both call
> shapes now fire E0706); the TY4b predicate fixtures pin with an explicit
> turbofish (`show_all::<Cat>(c)`, `inner::<T>(x)`). Text below describing the
> argument source is retained as design history and is **not normative**.

TY3 grows the [TY2 frame](TY2-synthesis-core.md) to type calls of generic functions and references to payload-free variants, by adding type-variable instantiation. It is the slice that makes `map::<Int, String>(nums, doubler)` and `Maybe::None::<Int>` type-check. Per the keystone, instantiation is **local, first-order, no Hindley-Milner** and **synthesis-only** — the combination of [no general subtyping](type-representation.md#the-assignability-relation), [no cross-signature inference](inference.md#the-boundary-never-across-a-signature), and [no checking-mode propagation](inference.md#the-one-mode) leaves nothing to a fixpoint engine.

## Goal

1. **Lift generic signatures.** A `fn map<A, B>(xs: List<A>, f: Fn(A) -> B) -> List<B>` lifts to a `Fn(…) -> …` whose param and return types contain `Ty::Var(A)` / `Ty::Var(B)` — the [TypeVarId allocator](../../../src/rust/crates/ck_types/src/lib.rs) TY1 stood up, used per-signature.
2. **Per-call-site instantiation.** At a `Call { callee, args }` whose callee is generic, allocate fresh `TypeVarId`s for each type parameter, **collect bindings** from exactly two sources ([inference.md](inference.md#generic-arguments)):
   - **Turbofish** — `parse_all::<Int>(xs)`, `Maybe::None::<Int>`, `[]::<Int>` (type-argument pins), plus the sibling letter-form coercion for a bare scalar, `8::u8` (§1b — no angle brackets). Pre-fills the binding map positionally before any other source runs.
   - **Argument types** — each argument synthesizes its type; the structural match against the (substituted) parameter type accumulates bindings as it descends (a `List<A>` parameter against a `List<Int>` argument binds `A = Int`).
3. **No expected-return source.** The locked synthesis-only model (2026-05-28) closes the door on pulling a type inward from the surrounding context. If a generic call sits as the RHS of `let r: List<Bool> = parse(xs);` and `parse`'s arguments do not pin `B`, the call fails to type-check — the LHS annotation is *not* a binding source. The fix is `let r = parse::<_, Bool>(xs);` (turbofish at the value site).
4. **Payload-free variant flow via tag-membership.** A `Ref` whose `Resolution` names a payload-free variant tag (`Maybe::None`) synthesizes the non-generic record `Maybe::None` ([type-representation.md](type-representation.md#payload-free-variants-carry-no-type-argument)). The flow into a `Maybe<Int>` slot is handled by case 2 of [`assignable`](type-representation.md#the-assignability-relation) — no inference. When tag-membership cannot pin `T` because the slot is itself generic-open, the user pins at the value site (`Maybe::None::<Int>`).
5. **Diagnose unpinnable variables.** If after walking the call site a `Var` has no binding, fire **E0706 cannot determine type argument**, naming the variable and citing the call.
6. **Diagnose conflicting bindings.** If two sources pin the same `Var` to mutually-unassignable concrete types, fire **E0707 conflicting type-argument bindings**, citing both sources.
7. **Intern instantiations.** A `Maybe<Int>` produced at two call sites is one `Ty` (one `Nominal { id: Maybe, args: [Int] }`). The interner backs the [open sub-question on recursive instantiation](type-representation.md#open-sub-questions) — keyed on `(TypeId, args)`, with `args` already normalized. **Deferred out of TY3 (2026-05-29):** structural `Eq` already makes two such `Ty`s compare equal and nothing in v0 expands a recursive type, so the interner is a not-yet-needed optimization — see [What's open](#whats-open).

## Gating fixture

- `let m: Maybe<Int> = Maybe::None;` — `Maybe::None` synthesizes to the non-generic record. Assignment fires case 2 of `assignable` (tag membership). No instantiation, no inference. The side-table records `Maybe::None` against the literal and `Maybe<Int>` against the binder.
- `let r = parse_all::<Int>(xs);` — the turbofish pins `T = Int` directly; the call's return synthesizes `List<Int>`; `r` binds to that.
- `let r = make_pair("a", 1);` for `fn make_pair<A, B>(a: A, b: B) -> Pair<A, B>` — `A = String`, `B = Int` from the arguments; `r : Pair<String, Int>`.
- An error case: `let m = Maybe::None; consume_anything(m);` where `consume_anything`'s param is generic-open and no other source pins `T` fires **E0706** at the call. Fix: `Maybe::None::<Int>` or `consume_anything::<Int>(m)`.
- An error case: `pair(1, "hi")` for `fn pair<T>(a: T, b: T) -> T` fires **E0707** at the call, citing both the `Int` (from arg 1) and `String` (from arg 2).

Goldens: `infer_from_args.cktest`, `unpinnable_variable.cktest`, `conflicting_bindings.cktest`, `turbofish_pin.cktest`, `payload_free_variant.cktest`, `variant_turbofish_pin.cktest`, `numeric_literal_turbofish.cktest` (all landed).

## Scope

- **In:** generic signature lifting; per-call instantiation; turbofish (universal — calls, variant refs, empty literals, numeric literals); the two new diagnostics; the instantiation interner.
- **Out:** `where`-bound predicates (TY4 — `T is Trait` is still a typing precondition TY3 ignores; the call types under the bound, the bound is checked at TY4); method-sugar (TY5); construction literals (TY6) — `Maybe::Some<Int>(1)` is a call of a generic record-tag constructor, so it falls in TY3, but `Box { val: 1 }` literal completeness is TY6.

## Design

### Bindings are one-directional — no unification

Unlike Hindley-Milner, TY3 does *not* unify two unknowns. The bindings collected from arguments are **`Var` ↦ concrete `Ty`** (or `Var` ↦ `Var` only when the binding propagates one generic call's variable into another's, e.g., `map(map(xs, f), g)`). The collection is a single in-order walk; once a `Var` is bound, a second source that disagrees is **E0707**, not a unify-and-merge. This is the simplification [inference.md · Why no inference engine](inference.md#why-no-inference-engine) describes; TY3 is its realization.

### Two sources, in order

Per [inference.md](inference.md#generic-arguments), TY3 consults exactly two sources at every call site:

1. **Turbofish** — consulted first. Pre-fills the binding map positionally before any argument is walked. A call's CST node carries a `Turbofish` child on the path segment; the lift reads each type-argument and binds it to the corresponding fresh `Var`.
2. **Argument types** — each argument synthesizes its type, then the structural match against the (substituted) parameter type accumulates bindings.

There is no third source. The surrounding context (the LHS annotation of a `let`, the declared return of the enclosing fn) **does not** contribute to a call's instantiation. The locked synthesis-only model (2026-05-28) makes this explicit.

### Payload-free variant has no T to infer at its own site

A `Maybe::None` reference always synthesizes the non-generic record `Maybe::None`. The widening to `Maybe<T>` is exactly case 2 of [`assignable`](type-representation.md#the-assignability-relation), applied at the boundary where the value enters a union slot. TY3 has no special "tag membership" rule for these — case 2 already handles them, *without inference*. The TY3-specific thing is the **diagnostic** when a `None` cannot reach any pinnable union (no turbofish, no argument, no concrete LHS): that is E0706, surfaced at the value site if the user wrote `Maybe::None::<…>` with bad arguments, or at the call site if it is the call's type-arg that cannot be pinned.

### The instantiation interner

A `Nominal { id: Maybe, args: [Int] }` and another `Nominal { id: Maybe, args: [Int] }` produced at two sites must be **the same `Ty`** by [identity in case 1](type-representation.md#the-assignability-relation). The interner is keyed on `(TypeId, &[Ty])` with deep equality on the `args` slice; the resulting handle (`InstId`?) deduplicates. This is what makes the [type-representation open sub-question on recursive instantiation](type-representation.md#open-sub-questions) decidable — the cycle `Tree<Int>` references its own `Tree<Int>` via the same interner entry; recursion terminates because the entry pre-exists.

### Generic record-tag constructors are calls

`Maybe::Some<Int>(1)` resolves (via [N4](../resolution/N4-qualified-paths.md)) to a constructor `FnId` whose signature is `<T>(T) -> Maybe::Some<T>`. TY3 instantiates it the same way it instantiates any generic call. The completeness of the resulting record (every field supplied) is automatic for `data` variants (the arity is the variant's payload arity, checked by TY2's E0701), so TY6's literal-completeness check does not apply to variant constructions.

### Diagnostic shapes

Three codes ship with TY3. Format mirrors [TY2's table](TY2-synthesis-core.md#diagnostic-shapes); the `Ty` display form is the one TY2 already added.

| Code | Primary | Secondary | Message template |
|---|---|---|---|
| **E0706** | the variant reference or the call expression whose `Var` could not be pinned | the type parameter's declaration (`<T>` in `fn f<T>(…)` or in the `data` head) | "cannot determine type argument `T` for `name`" |
| **E0707** | the call's argument-list span (or the turbofish if it is one of the sources) | one secondary per binding source — each conflicting argument, the turbofish | "conflicting bindings for `T`: `S₁` from \{source 1\}, `S₂` from \{source 2\}" |
| **E0708** | the turbofish `::<…>` | the callee's `<…>` declaration | "turbofish provides *M* type arguments, `name` declares *N*" |

E0706 names the unpinned variable at the **use site** of the value whose `T` is open — the variant reference for the `Maybe::None` case, the call expression for an unpinned `fn first<T>(xs: List<T>) -> Maybe<T>` whose argument list does not mention `T`. The secondary points at the declaration so the user reads "this `<T>` here, at this use, has no source." The remediation hint is always the same: pin via turbofish at one of the value sites (`Maybe::None::<Int>` or `first::<Int>(xs)`).

E0707 carries **N** secondaries — one per source that pinned the same `Var`. This is the structural reason it is distinct from [TY2's E0702](TY2-synthesis-core.md#diagnostic-shapes) (one argument span only): collapsing both sources into one diagnostic would force the reader to chase the second.

## What's open

- **`Var ↦ Var` bindings.** When does a generic call propagate its own variable into another generic call's variable rather than fixing a concrete `Ty`? Use case is nested `map(map(xs, f), g)`: the inner `map` binds its `B` to whatever `f`'s codomain is, and the outer's `A` then comes from that. **Locked (2026-05-28): a final pass over the binding map closes each `Var → Var` chain into its concrete endpoint; an unclosed chain ⇒ E0706.** The closure is single-pass and bounded by the binding-map size — cheap.
- **Partial turbofish.** `f::<_, String>(x)` — pin the second only? Or require all-or-nothing? **Locked (2026-05-28): all-or-nothing for v0.** The `_` slot is "infer from the argument source," which is exactly what arg-driven inference already handles; adding partial turbofish as a separate source duplicates the existing two-source machinery and re-opens the [no Hindley-Milner](inference.md#why-no-inference-engine) door. Cost: a user who wants to pin one slot restructures or fully writes the turbofish.
- **`E0707` vs. the case-1 `assignable` failure.** A conflicting binding is in some sense just "the expected `Var=Int` slot does not accept the `Var=String` argument" — i.e., a case-1 identity fail on the post-binding signature. Is the conflict a *distinct* diagnostic (E0707, "conflicting bindings, here and here") or the existing argument-mismatch (E0702 from TY2)? **Locked (2026-05-28): distinct code.** E0707 carries *N* binding-source secondaries (each argument site, the turbofish); E0702 carries one (the argument). Collapsing the conflict into E0702 erases the second source the user needs to see, and reports the wrong primary (the argument-vs-parameter pair, not the variable that disagrees). The two codes describe genuinely different shapes; [errors at the core](../../errors.md) wins over registry-economy. Cost: one more code in the [E07xx block](../08-diagnostics.md#the-code-block-scheme).
- **Instantiation per-actor.** When TY3 lands together with [N8](../resolution/N8-actor-decl.md), a `receive<Ping>(msg) { … }` slot is a generic function with `Ping` already pinned in the slot header. The instantiation is therefore *fixed at the slot's declaration*, not at a call. Whether to interleave with TY3 or grow it as a thin slot-specific case is the surface — **Locked (2026-05-28): thin case, same machinery.** [N8](../resolution/N8-actor-decl.md) puts `Ping` directly in the slot's message-type slot; TY3 treats the slot body as a generic body whose binding map is *pre-seeded* from the slot header, then walks. The seeding step is one extra source on top of the [turbofish / arguments](#two-sources-in-order) pair — no new code path. The actor case is therefore a `receive` row's slot header registering a single binding before the body walks; nothing else changes.
- **The recursive-instantiation cache key.** [type-representation.md · open](type-representation.md#open-sub-questions) names this. The 2026-05-28 lock was "slice-equal over interned `Ty`s, keyed on `(TypeId, args)`," giving O(1) compare and recursive-type termination. **Revised 2026-05-29: deferred out of TY3.** It is an *optimization*: `Ty` already compares structurally (derived `Eq`), and there is no infinite-expansion path today because a `Nominal { id, args }` is a leaf referencing its `TypeId` — the checker never eagerly expands a `data` definition, so a `Tree<Int>` that mentions its own `Tree<Int>` is just two equal leaves, not an expanding cycle. The interner lands when a measured compile-time cost or a genuine recursive-expansion site (e.g. monomorphization in the runtime stage) creates the need.
- **Effect rows on generic calls.** A `fn fetch<R>(url: String) -> R effect Net` propagates the row at every instantiation. TY3 does not check the row (that is `ck_effects`), but it must keep the row attached to the instantiation so the effect pass reads the same handle. The 2026-05-28 lock was "extend `Ty::Fn` with an effect-row slot now (carry-through only)." **Revised 2026-05-29: deferred out of TY3.** No effect-row type exists yet and the signature pass does not lift effect ops, so the slot would have **no producer and no consumer** — a dead field, against the [no-speculative-debt](../../../CLAUDE.md) stance. The slot lands with `ck_effects`, the stage that first populates it; the one-field retrofit on `Ty::Fn` construction sites is accepted as that stage's cost.
- **Existential closure over `Error`.** TY3 instantiates generics; [TY8](TY8-or-surface-and-panic-payloads.md) types the closed `Error` existential. If a generic call returns `T or SomeError`, does TY3 see the `or` and just produce the union (yes — TY1 normalization handles that), or does it interact with the closed-existential lookup? **Locked (2026-05-28): TY3 sees a plain union.** A `T or SomeError` signature lifts via [TY2's `TypeRef → Ty`](TY2-synthesis-core.md#the-typeref--ty-lift) to a `Ty::union([Var(T), Nominal(SomeError)])` and instantiates the `Var(T)` like any other; the union flows through [`assignable` case 2](type-representation.md#the-assignability-relation) as the union of two members. The `Error`-as-a-type existential is only consulted at the [`catch` boundary](TY8-or-surface-and-panic-payloads.md) and at the [exhaustive `or`-surface match](errors-and-narrowing.md), both downstream. Keeping the lookup TY8-local matches the [closed-existentials principle](traits-and-dispatch.md#closed-existentials): the existential is *one* surface, not a generic-instantiation concern.

## Deferred to later slices

`where`-bound predicates (TY4) — TY3 instantiates but does not yet check `where T is Trait`. Method-sugar (TY5) — receiver-typed method resolution interacts with instantiation but lands later. Construction-literal completeness (TY6).

**Turbofish at non-call value sites.** The [universal-turbofish design](inference.md#turbofish-the-universal-explicit-pin) attaches `::<T>` at five sites: generic call, variant reference, empty list, empty map, numeric literal. TY3 ships **three of the five**:

- **Generic call** (`f::<T>(x)`) — landed.
- **Variant reference** (`Maybe::None::<Int>`) — landed. The resolver now collects each `data` declaration's variants (with their own `TypeId`s and a per-parent `DataInfo` side-table on the interner), the path resolver returns a new `Resolution::Variant` for same-module variant access, and the TY3 walker reads the trailing turbofish off the variant's `PathExpr` CST and expands the parent's lowered union with the pinned arguments. The `data_variants` infrastructure also feeds [type-representation.md · data is tagging](type-representation.md#data-is-tagging-not-a-subtype-lattice) — `Maybe<Int>` at type position lifts to `Maybe::Some<Int> or Maybe::None` so a bare `Maybe::None` flows in by [case 2 of `assignable`](type-representation.md#the-assignability-relation).
- **Numeric literal** (`8::i32`) — landed, via the letter-form coercion (§1b), not the bracketed `Turbofish` node. The parser accepts an optional `::Type` coercion postfix on a numeric `Literal` token; the type lift reads it and pins the literal's primitive width (`i32` / `i64` / `u16` / `f64`) against the literal kind (a float coercion on an `IntLit`, or vice versa, fails the kind gate). A bare numeric literal still synthesizes its unlimited default (`Int` / `F64`).

Remaining follow-ups:

- **Empty list** (`[]::<Int>`) and **empty map** (`{}::<String, Int>`) — both blocked on TY6's empty-literal HIR *and* on `List` / `Map` not being real `TypeId`s yet (no stdlib-types pass). The parser has no `MapExpr` at all, so the empty-map form is twice blocked. Each lands as a thin extension of the [TY3 reader](#two-sources-in-order) at its own site once those preconditions exist.

Cross-module variant access (`Mod::Maybe::None`) is also still deferred — `paths.rs::deeper_segment` returns `None` when narrowing a `Mod::Type::Variant` segment past a foreign-module type. Same-module variants cover the gating fixtures; cross-module follows when [N4 · paths](../resolution/N4-qualified-paths.md) widens.
