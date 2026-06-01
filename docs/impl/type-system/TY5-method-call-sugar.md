# TY5 — Method-call sugar

**Status:** ✅ **TY5 landed 2026-05-30.** The `MethodCall` HIR node, the receiver-typed rewrite, and the not-found / ambiguous diagnostics shipped; goldens at `tests/types/method_call_rewrite.cktest`, `method_call_via_bound.cktest`, `ambiguous_method.cktest`, `unknown_method.cktest`. Depends on [TY4](TY4-constraints-and-coherence.md) (the coherence table is what picks the trait). Crate: [`ck_types`](../../../src/rust/crates/ck_types/src/lib.rs). Design keystone: [traits-and-dispatch.md · Method-call sugar](traits-and-dispatch.md#method-call-sugar--closing-the-resolvers-wall); the resolver wall is at [resolution/README.md · Method-call sugar](../resolution/README.md#method-call-sugar).

**Diagnostic codes — reassigned from the design draft.** This doc originally named the method-not-found / ambiguous codes **E0713 / E0714**, but the [L1 collection-literals slice](../slices.md) landed first and took `E0713`–`E0715` (empty-pin / heterogeneous / over-capacity list literals). So TY5 ships **E0728 method not found** and **E0729 ambiguous method** instead. **E0720** (method on a `Nothing` receiver) is shared with [TY7](TY7-exhaustive-match-and-narrowing.md) as the design intended. **E0725 method-call on a closed existential** is **deferred to [TY8](TY8-or-surface-and-panic-payloads.md)** — there is no `Error`-existential `Ty` to call a method on until TY8 lands it, so the code has no trigger yet.

**What landed.** A trait method's receiver is its **first explicit parameter** — CkLang has [no privileged `self`](../../traits.md) (`fn show(t: T) -> String`), so a call `r.f(args…)` matches a method whose parameter list has `args.len() + 1` entries. The candidate set is the coherence-table rows for a concrete nominal receiver ([`ProjectCoherenceTable::traits_for`](../../../src/rust/crates/ck_types/src/coherence.rs)) or the enclosing `where`-bounds for a symbolic `Ty::Var` receiver — intersected with the [`TraitMethodTable`](../../../src/rust/crates/ck_types/src/trait_methods.rs) "declares method `f` at arity `n`". Exactly one → recorded in `TypeckResults::resolved_method` (a `(TraitId, Symbol)`, **not** a `(TraitId, FnId)` — trait method signatures carry no `FnId` in v0; only `impl` bodies do). The resolution lives in [`method_call`](../../../src/rust/crates/ck_types/src/method_call.rs).

**Return-type-parameter binding (landed).** A method declared `-> T` returns the *receiver's own type*: `fn duplicate(t: T) -> T` called as `c.duplicate()` on a `Cat` types `Cat`, not the fail-soft `Unknown`. The trait-method table lifts each trait's **primary** type parameter (the `T` in `trait Clone<T>`) to a `Ty::Var`, and the resolver substitutes the receiver type for it at the call site ([`subst_var`](../../../src/rust/crates/ck_types/src/instantiate.rs)). Only the first type parameter is bound — the coherence table keys on the implementing type (the first type argument), so that is the parameter the receiver pins; a method naming a *second* type parameter stays `Unknown` (sound fail-soft). Goldens: `tests/types/method_call_returns_receiver.cktest` (a `-> T` body whose `-> String` declaration now mismatches, firing **E0703** — the proof the result type is `Cat`) plus the `return_type_parameter_binds_to_the_receiver` unit test.

**Receiver-parameter check (landed).** The receiver is **argument 0**: a candidate whose first parameter does not accept the receiver's type is not callable as `r.f(…)`. `resolve_method_call` substitutes the primary type parameter into the receiver slot too and partitions the name+arity matches on `assignable(receiver, params[0])` — so a wrong receiver neither resolves nor causes a spurious ambiguity. Exactly one accepting candidate → resolved; a match rejected *only* on the receiver → **E0702** (`argument has type … parameter declared with type …`, secondary on the trait method's receiver parameter); no match at all → **E0728**. Golden: `tests/types/method_call_receiver_mismatch.cktest` (a method whose receiver slot is `Int`, called on a `Cat`) plus the `receiver_not_assignable_to_first_parameter_is_a_mismatch` unit test.

**Deferred (v0).** (1) Checking the **remaining** arguments (parameters `1..`) against the call's arguments — only the receiver (argument 0) is checked today; the rest are synthesized for side-table totality but not assignability-checked. (2) Substitution of a *second* trait type parameter (the coherence row only pins the first), which stays `Unknown`. (3) E0725 (closed existential), with TY8.

TY5 closes the [resolver's second deferred wall](../resolution/README.md#the-two-deferred-walls): `p.show()` cannot be resolved by the name resolver because choosing the trait needs `p`'s type. The resolver lowers a method call to an *unresolved-method* HIR node; TY5 walks the node with the type of `p` in hand and rewrites it to the canonical `Show::show(p)`.

## Goal

1. **Land the unresolved-method HIR node.** [N6](../resolution/N6-hir-lowering.md) lowers `p.show()` into a placeholder today; TY5 needs a real `ExprKind::MethodCall { receiver, name, args }` to walk. This is an additive change to `ck_hir::ExprKind` — and the slice that demands a span on the **method name** (in addition to the call's outer span), because the diagnostics name the method.
2. **The three-step rewrite** ([traits-and-dispatch.md · Method-call sugar](traits-and-dispatch.md#method-call-sugar--closing-the-resolvers-wall)):
   1. Synthesize `receiver`'s type `TR` (via [TY2](TY2-synthesis-core.md)).
   2. Look in the [coherence table](TY4-constraints-and-coherence.md) for every trait `Tr` such that `impl Tr<…, TR, …>` exists and `Tr` declares a method named `name` with arity `args.len() + 1`.
   3. **Exactly one** → rewrite the node to `Tr::name(receiver, args…)` and re-check as an ordinary call. **Zero** → **E0713 method not found**. **More than one** → **E0714 ambiguous method**, listing every candidate trait and naming the canonical `Tr::name(receiver)` form as the remedy.
3. **Generic-receiver case.** When `TR` is a `Ty::Var(T)` under a `T is Trait` constraint, the trait-set is exactly that constraint's traits (intersected with those declaring `name`); the same single-impl rule applies, but the candidate set is computed from `where` rather than the coherence table.
4. **Update the side-table.** The rewritten call gets its result-type recorded against the original `MethodCall` `ExprId`; downstream readers (effects, runtime) never see the unresolved form.

## Gating fixture

The three from the cascade table:

- `p.show()` for a `record P { … } composes Show` rewrites to `Show::show(p)` and the side-table records `String` (or whatever `Show::show` returns).
- A method on a generic-typed receiver: `fn describe<T>(x: T) -> String where T is Show { x.show() }` rewrites `x.show()` to `Show::show(x)` because the bound supplies the candidate set.
- An ambiguous method: a `Cat` that `composes Show` *and* `composes Pretty`, both declaring `fn format(self) -> String`. `cat.format()` fires **E0714** at the `.format` name, listing `Show` and `Pretty` and naming the canonical `Show::format(cat)` / `Pretty::format(cat)` rewrite.
- An unknown method: `(0).beep()` fires **E0713** at `.beep`, naming the type `Int` and the method name.

Goldens: `method_call_rewrite.cktest`, `method_call_via_bound.cktest`, `ambiguous_method.cktest`, `unknown_method.cktest`.

## Scope

- **In:** the `MethodCall` HIR node; the receiver-typed rewrite; the three new codes (E0713 / E0714 / E0725); the side-table update.
- **Out:** dot-access for field reads (`p.field`) — that lowers as a separate `FieldAccess` HIR node, typed by [TY4](TY4-constraints-and-coherence.md#trait-field-access-is-typed-by-the-manifest-bound) (trait fields) or [TY6](TY6-construction-and-projection.md) (record fields). TY5 is **method calls only** (`p.name(args…)`, distinguished by the `()`); the parser already separates the two.

## Deferred wall — why TY5 cannot run with the resolver

[traits-and-dispatch.md · Method-call sugar](traits-and-dispatch.md#method-call-sugar--closing-the-resolvers-wall) explains the deferral. The structural reason: a name resolver chooses a callee from the call's *syntactic* head; method sugar's "head" is `p.show`, and `show` is **a trait method's name** that has no scope-stack entry until a trait is picked. Picking the trait needs `p`'s type. So the resolver lowers the unresolved form and TY5 closes it — the same pattern as Rust's MIR builder for `place.method(…)`.

The slice ordering inside the type-system cascade is forced by this dependency too: TY5 needs [TY4](TY4-constraints-and-coherence.md)'s coherence table (the candidate-set source) *and* [TY3](TY3-generics-and-instantiation.md)'s `where`-bound machinery (the constraint-driven candidate set). TY5 is the bridge that turns "what's the type of this receiver" into "which trait method is this call."

## Design

### The rewrite is a side-table entry, not a node mutation

After TY5 walks a `MethodCall`, the side-table contains its result type and the runtime/effects passes read it as an ordinary call against `Tr::name`. To avoid re-walking the receiver and arguments, TY5 leaves the original `MethodCall` node in place and records the chosen `(Tr, name)` against its `ExprId` (a new field on `TypeckResults` — `resolved_method: HashMap<ExprId, (TraitId, FnId)>`). Downstream readers consult this field and treat the node as a call of `Tr::name`; **the HIR itself is not rewritten in place.**

This is the [resolution-on-the-node + everything-else-in-side-tables](../resolution/N6-hir-lowering.md#what-landed) pattern from N6, applied to TY5: the resolution-equivalent (the chosen trait + fn) lives next to the call, the type lives in the side-table.

### Why this enables incremental compilation

The side-table choice is what makes per-module typeck caching tractable. Because `ExprId` is body-local, a function's typeck result is *exactly* the side-table over its body's `ExprId`s — self-contained, with no cross-body keys to invalidate. Because the HIR is immutable after [N6](../resolution/N6-hir-lowering.md#what-landed), a module's bodies are stable across cache lookups. A per-body typeck result depends on three explicit, individually-addressable inputs: (a) its own HIR, (b) the `Ty::Fn` signatures of every cross-module function it calls, (c) the coherence-table rows for the traits it uses. Edit one module → only the bodies whose (a)+(b)+(c) fingerprint changed need recompute; everything else replays from cache. This is the [salsa-style query memoization](../01-front-end.md#workspace-layout) the planned [`ck_db`](../01-front-end.md#workspace-layout) wraps — and `ck_db` is empty today only because no consumer query exists yet, not because the design is open.

The alternative — storing the resolved `(TraitId, FnId)` *on* the `MethodCall` HIR node — would mutate the HIR post-typeck. Salsa would then have to invalidate the **HIR query** on every typeck rerun, and the HIR query is much more expensive than a typeck-only one. The side-table preserves N6's immutability invariant so salsa memoizes the cheap layer, not the expensive one.

### The arity match includes the receiver

A trait declares `fn show(self) -> String` — the `self` is the receiver, so a call `p.show()` has zero non-receiver arguments and matches the one-parameter trait method. TY5's candidate filter checks `args.len() + 1 == method.params.len()` and identity of the receiver type against the trait's `self`-position parameter type. The latter is the standard [`assignable`](type-representation.md#the-assignability-relation) check.

### Ambiguity is reported, never silently picked

The [strict-orphan rule](traits-and-dispatch.md#coherence--the-strict-orphan-check) gives at most one impl per `(Trait, Type)`, so multi-candidate ambiguity only arises when **multiple traits** declare the same-named method and the receiver satisfies more than one. The error names every candidate; the user picks via the canonical `Tr::name(p)` form. **TY5 never picks by heuristic** — there is no "more specific trait" notion in CkLang (no specialization).

### Span policy for the diagnostic

[traits-and-dispatch.md](traits-and-dispatch.md) names "the method" in the error; the span needs to land on the method-name identifier (`.show` part), not the full call. This is one reason the `MethodCall` HIR node needs a separate `name_span` field — TY5 reads it for both E0713 and E0714.

## What's open

- **The `MethodCall` HIR node's shape.** Three fields are clearly needed (`receiver: ExprId`, `name: Symbol + Span`, `args: Vec<ExprId>`); a fourth is debatable: should the *resolved* `(TraitId, FnId)` live on the node (mutating the HIR tree post-typeck) or in the side-table (keeping the tree immutable, per [N6's invariant](../resolution/N6-hir-lowering.md#what-landed))? **Locked (2026-05-28): side-table.** Beyond preserving the N6 immutability rule, the side-table choice is what enables salsa-style incremental compilation: edit one module → only the bodies whose dependency fingerprint changed recompute; everything else replays from the cache. Storing the resolution on the HIR node would mutate the HIR post-typeck and force the salsa layer to invalidate the more expensive HIR query on every typeck rerun. See [Why this enables incremental compilation](#why-this-enables-incremental-compilation).
- **Should the rewrite re-check the receiver?** After picking the trait, the receiver must satisfy `Tr`'s receiver-position parameter (typically `self: T`). TY5 already has the synthesized `TR`, so the check is a single `assignable(TR, trait_self_ty)` call. *Lean: yes, perform the check; a failure is E0702 (TY2 argument mismatch), not a new code.*
- **Receiver-mutation methods.** `Buffer<T>::push(self, x: T)` lowered as `buf.push(x)` — does TY5 distinguish the "self by reference" case from the "self by value" case? Per [the buffer model](../memory-model/buffers-and-spans.md), `Buffer<T>` is a mutable build-primitive; `push` mutates in place. The receiver-typing question (does `self` need to be a mutable binding?) is a [memory-model](../memory-model/README.md) concern, not TY5's; the type-level check is the same `assignable` call. *Lean: TY5 leaves the mutability question to the ownership pass; method calls under TY5 are uniformly value-receiver from the type-system's standpoint.*
- **Static methods on a trait.** A trait method declared without a `self`-position parameter (`fn parse(s: String) -> T`). Can it be method-call-sugared? `Parser::parse("…")` is the canonical form ([syntax.md](../../syntax.md#method-calls-and-their-root-form)); is `"…".parse::<Parser>()` legal? *Lean: no — method sugar requires a receiver-position parameter; static-position trait methods are called canonically only. Document explicitly.*
- **Methods on `Nothing` / `Unit`.** `Panic::raise(p, "")` has type `Nothing`; a chained `Panic::raise(…).show()` is meaningless. Does TY5 reject method calls on `Nothing` with a specific diagnostic, or let case-3 of `assignable` silently accept everything? **Locked (2026-05-28): reject with a specific message.** A method call on a `Nothing`-typed receiver is structurally dead code: the receiver terminates the actor's stack, so the call never runs. The diagnostic is **E0720 unreachable code after `Nothing`** (reused from TY7, applied to the chained call). The message names the receiver expression and reads "method call on an expression that terminates the actor's stack is dead code."
- **Interaction with closed existentials.** [TY8](TY8-or-surface-and-panic-payloads.md) types `e: Error` as the closed existential. A `e.show()` would dispatch through the `Error` trait's `Show` participation — but `Error`-as-a-type has no static `Show` impl, only a per-concrete impl. **Locked (2026-05-28): `.method()` on an `Error` existential is an error; the user must `match e { Concrete -> … }` first.** This is the language's signature discipline — runtime polymorphism is `data` + `match`, not vtable dispatch through an existential — applied uniformly to method-sugar. *That is the power of this language* (user, 2026-05-28): one way to do runtime polymorphism, greppable everywhere. The dispatch then resolves at the concrete type the arm narrows to, monomorphic and crisp. New code: **E0725 method call on closed existential** (after the TY5-TY8 block; the gap is per the [registration-by-concern rule](../08-diagnostics.md#assignment-within-a-block)), message naming `Error` and pointing the user at `match`.

## Deferred to later slices

Construction completeness (TY6) is independent — TY5 produces a typed call, TY6 produces a typed record. Exhaustive `match` (TY7) and narrowing — TY5 may consume narrowed receivers (`x is Cat`'s arm has a narrowed `x: Cat` over which `.show()` resolves crisply); the narrowing is TY7's, the resolution under it is TY5's. `or`-surface (TY8) — a method call returning `T or E` is a call whose return is checked against the surface, no method-sugar-specific consideration.
