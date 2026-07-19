# TY2 — Synthesis core

**Status:** landed. Depends on [TY1](TY1-type-ir-and-assignability.md) (the `Ty` IR + [`assignable`](type-representation.md#the-assignability-relation)) and on [N6](../resolution/N6-hir-lowering.md) (the owned HIR `Body` this slice walks). Crate: [`ck_types`](../../../src/rust/crates/ck_types/src/lib.rs). Design keystone: [inference.md](inference.md).

TY2 is the first slice that *walks an expression*. It lands the **single-mode** synthesis frame — "what type does this expression have?" — over the small expression set N6 currently lowers: literals, value references, `let` statements, blocks, and calls. Every later slice (TY3–TY8) extends this frame; TY2 establishes it.

> **Vocabulary note.** This file uses "check" only as shorthand for the **assignability assertion** `assignable(synth, expected)` that fires at every declared boundary — `let` annotation, argument vs parameter, body return vs declared return. There is **no** separate checking *mode* in the walker, no expected-type parameter threaded through `synth`, no "expected pulls a type inward" behaviour. The walker synthesizes every expression bottom-up; the boundary asserts the relation; that is the whole frame. The slice was drafted under a "bidirectional core" working title; the [synthesis-only lock](inference.md#the-one-mode) of 2026-05-28 removed the second mode and the file was renamed at that point.

## Goal

1. **The single-mode synthesis walk** of [`ck_hir::Body`](../../../src/rust/crates/ck_hir/src/expr.rs), keyed by `ExprId`. Results live in a [`TypeckResults`](#the-typeckresults-side-table) side-table, one `Ty` per `ExprId`. The walk is per-function and free of cross-function state.
2. **The synth-then-assignable rule** from [inference.md](inference.md#the-one-mode): at every declared boundary (`let` annotation, argument vs parameter, body return vs declared return), synthesize `e ⇒ S` and require [`assignable(S, T)`](type-representation.md#the-assignability-relation) where `T` is the slot's *manifestly written* type. The slot's type never reaches into `e`.
3. **The frame for the current HIR**:
   - `Lit` — per-kind synthesis: `Int` → `Ty::Primitive(Int)` (the [default integer](type-representation.md#numeric-types-and-literals)); `Float` → `Ty::Primitive(F64)`; `Bool` → `Ty::Primitive(Bool)`; `Char` → `Ty::Primitive(Char)`; `Str` splits the span — `""` synthesizes `Ty::EmptyString`, a non-empty `"…"` synthesizes `Ty::String` ([types.md](../../types.md#the-string-and-emptystring-types)). A bare numeric literal **always** synthesizes to its default (`Int` / `F64`); to produce a fixed-width value, the user writes the letter-form coercion at the literal site: `8::u8`, `3.14::f32` (§1b — no angle brackets; [inference.md · Turbofish](inference.md#turbofish-the-universal-explicit-pin) covers the coercion/turbofish split). There is no width-narrowing rule in the walker.
   - `Ref(Resolution)` — value-reference synthesis from the [resolver's handle](../resolution/N6-hir-lowering.md#what-landed): `Local(LocalId)` reads its type from the body-local table the walk maintains as it descends through `Let` statements; `Item(ItemRef::Fn(_))` and `Item(ItemRef::Const(_))` read from the [signature pre-pass](#what-lift_signatures-lifts) cache; `Op(OpId)` reads from the same cache. `Item(ItemRef::Module | ::Type | ::Actor)` cannot reach TY2 — [N4](../resolution/N4-qualified-paths.md) rejects type/module heads at value position with **E0303** — but is handled defensively as `Ty::Unknown` so a stray case never panics. `Unresolved` lifts to `Ty::Unknown` silently (N3 already diagnosed).
   - `Let { binder, value }` — `let x = e;` synthesizes `e` and binds the `LocalId`; `let x: T = e;` synthesizes `e ⇒ S`, asserts `assignable(S, T)`, and binds with the *manifest* `T` (annotation lift via the [`ck_syntax` projection](#the-typeref--ty-lift) added by this slice). `Let { binder: None, value }` (a compound pattern N6 has not decomposed yet) still types `value` and records its side-table entry, but binds no local — see the locked [What's open](#whats-open) entry.
   - `Block { stmts, tail }` — types the statements left-to-right (each `Let` extends the local table; each `Expr(_)` stmt types its expression and discards the type), then types `tail`. A block's type is `tail`'s type, or `Unit` if `tail` is absent (the [`Unit` block rule](../../syntax.md#statements)); a block whose `tail` has type `Nothing` synthesizes `Nothing` (the [stack-termination](type-representation.md#the-ty-representation) propagates through).
   - `Call { callee, args }` — synthesizes `callee` (must be a `Fn(params) -> ret`), then for each argument synthesizes `args[i] ⇒ Sᵢ` and asserts `assignable(Sᵢ, params[i])`, then the call synthesizes `ret`. Argument count must match.
   - `Unsupported` — a spanned placeholder a later slice replaces. Types as `Ty::Unknown`, no diagnostic; the body still has a total side-table.
4. **The declared-return frame.** A function body lowers to one `Body`; TY2 synthesizes it and asserts `assignable(body, declared_return)`. The trailing-expression rule of the [syntax model](../../syntax.md#statements) falls out: a function declared `-> Unit` whose trailing expression synthesizes `Int` errors as **E0703**. A `-> Nothing` (a body that always panics) is satisfied by case 3 of `assignable`.
5. **Four new `E07xx` codes** — the first to ship in the type-system block. Full diagnostic shape in [Diagnostic shapes](#diagnostic-shapes):
   - **E0701** wrong arity at a call site;
   - **E0702** argument-type mismatch (the cascade-table fixture);
   - **E0703** trailing-expression type does not match declared return;
   - **E0704** unknown-callee (the callee synthesizes to something that is not a function type).

## Gating fixture

One body per fixture, one diagnostic (or none for the baselines):

- `let_infers_int.cktest` — `let x = 0;` followed by a reference to `x` synthesizes `Ty::Primitive(Int)`; the side-table records that type against both the `Lit` and the `Ref`. No diagnostic.
- `trailing_expr_unit_mismatch.cktest` — `fn f() -> Unit { 0 }` fires **E0722** (this golden shipped under **E0703**; TY8 folded E0703 into the general return-surface check **E0722** — see below), primary span on the trailing `0`, secondary on the `-> Unit` arrow, message names both types.
- `arg_type_mismatch.cktest` — `fn double(x: Int) -> Int { x }` called as `double("hi")` fires **E0702** at the `"hi"` argument; secondary points at `x: Int` in the callee.
- `arity_mismatch.cktest` — `double()` and `double(1, 2)` each fire one **E0701** at the call's argument list; message reads "expected 1 argument, found 0/2".
- `unknown_callee.cktest` — `let x = 1; x()` fires **E0704** at the `x` callee; message reads "expected a function, found `Int`".
- `clean_body.cktest` — `fn id(x: Int) -> Int { x }` types with no diagnostics, side-table assigns `Int` at every node.

Goldens live under `tests/types/`, mirroring `tests/resolve/`.

## Scope

- **In:** the single-mode synthesis walk over the N6 frame (Lit / Ref / Let / Block / Call / Unsupported); the declared-return boundary assertion; the four new codes above; the [`ExprId`-keyed `TypeckResults`](#the-typeckresults-side-table); the [`lift_signatures` pre-pass](#what-lift_signatures-lifts) over the linked module set; the [`TypeRef → Ty` lift](#the-typeref--ty-lift) for the shapes the current corpus uses; the [`Ty::Unknown`](#tyunknown-the-absorbing-fail-soft-sentinel) variant + its assignability short-circuit.
- **Out:** generics and turbofish (TY3); constraints and `where`-bound calls (TY4); method-sugar (TY5 — the call here is the canonical `path(args)` form only); record / list / map literals (TY6); `match` and narrowing (TY7); the `or`-surface, `catch`, `Panic::raise` payload typing (TY8). Lambdas are out — they synthesize a `Fn(…) -> _` per [inference.md](inference.md#the-one-mode), but no current HIR node lowers a lambda; the frame grows when one does. Effect-row checking is the [effect-graph stage](../README.md#planned-documents), not TY2.

## Design

### One mode, one walk

The walker has **one** mode — `expr ⇒ Ty`. Every node synthesizes a single `Ty` bottom-up; the side-table records one `Ty` per `ExprId`. Boundary assertions (`let` annotation, argument vs parameter, body return vs declared return) are **separate** from the walk: each is a `assignable(synth, declared)` call that fires after the child has synthesized. There is no expected-type parameter threaded through the walker, no second-mode case branch, and no "the declared type pulls a different shape out of the child."

The forms that look like they need a second mode (lambda body return — later; empty `[]` literal — TY6; payload-free variant flow — TY3) are actually [check-only forms](../../syntax.md#statements) or [tag-membership flows](type-representation.md#the-assignability-relation): they are *typed at the boundary* against the declared slot, never inferred against it. Each is one arm of the walk, structurally distinct from the rest.

### The pipeline: signatures first, then bodies

TY2 runs in two phases:

1. **`lift_signatures`** — one walk over every `FnId` / `ConstId` / `OpId` in the linked module set, lifting declared types into a side-table cache. Mirrors [N2's effect-uniqueness](../resolution/N2-effect-uniqueness.md) pass shape: loader-agnostic, project-global, sequential, builds *before* any body is walked.
2. **Per-body walk** — for each `fn` body and `const` initializer with a resolved [`Body`](../../../src/rust/crates/ck_hir/src/expr.rs), one independent walk producing one `TypeckResults`. Bodies do not refer to each other's locals; the walks are independent and could parallelize (TY2 ships them sequential; the property is what matters).

Forward references inside a module ("a function calls one declared later in the same module") are absorbed by the pre-pass: by the time any body walks, every reachable callee has a known `Fn`-shape `Ty`.

### What `lift_signatures` lifts

For each `FnId` in the build: a `FnSignature { params: Vec<Ty>, ret: Ty }`. Parameter and return types lift via the [`TypeRef → Ty`](#the-typeref--ty-lift) walk. If any slot is unresolved or its shape is not yet supported, the slot lifts to `Ty::Unknown` (silent — N3/N4 already diagnosed); the body still type-checks against the partial signature, with `Unknown` short-circuiting `assignable`.

For each `ConstId`: the const's annotated type, lifted the same way. Its initializer body synthesizes, then `assignable(synth, annotated)` asserts at the binding.

For each `OpId`: the op's signature, lifted from the effect declaration's op header. Op signatures were [deferred at N1](../resolution/N1-hir-symbol-table.md) ("Operation *signatures* (params / return) are not collected until the type stage") — this is that stage. The lifted signature looks the same as a fn's; the *effect-row* implication of calling an op is [`ck_effects`](../../effect-rows.md)' concern, not TY2's.

The cache lives in `ck_types` (the type stage owns it):

```rust
pub struct SignatureTable {
    fns:    HashMap<FnId,    FnSignature>,
    consts: HashMap<ConstId, Ty>,
    ops:    HashMap<OpId,    FnSignature>,
}
```

It is read-only after the pre-pass; body walks look up but never mutate.

### The `TypeRef → Ty` lift

`ck_syntax` gains the smallest set of accessors TY2 needs (the [N6-deferred](../resolution/N6-hir-lowering.md#deferred) projections):

- `Param::ty()` — the parameter's annotation (always present; per [00_why.md](../../00_why.md) every parameter is annotated).
- `FnDecl::return_type()` — the declared return.
- `LetStmt::ty()` — the optional `let x: T = e` annotation.

Each returns an `Option<TypeRef>` shaped after the rest of N6's projections. The lift then walks the `TypeRef` and produces a `Ty`:

- A path resolved to a primitive (`Int`, `Bool`, `Char`, `f64`, `String`, `EmptyString`, `Unit`, `Nothing`) → the corresponding `Ty` variant.
- A path resolved to a nominal `TypeId` → `Ty::Nominal { id, args: [] }` (no generic instantiation yet — TY3).
- A `Fn(A, B) -> R` shape → `Ty::Fn { params: [⟦A⟧, ⟦B⟧], ret: ⟦R⟧ }` (each component lifted recursively).
- A union `A or B` → `Ty::union([⟦A⟧, ⟦B⟧])` (using [TY1's normalizer](type-representation.md#union-normalization)).
- Any unresolved head, unsupported shape, or generic argument list → `Ty::Unknown` (silent).

The lift is recursive but bounded: each `TypeRef` shape is finite, and the recursion follows the source structure without cycles. Generic instantiation (`Maybe<Int>`) lands with TY3, which grows this walk.

### `Ty::Unknown`: the absorbing fail-soft sentinel

TY2 extends TY1's `Ty` enum with one new variant — `Ty::Unknown` — and adds one short-circuit in `assignable`:

```rust
pub fn assignable(from: &Ty, to: &Ty) -> bool {
    // TY2: fail-soft short-circuit. The upstream pass already reported the
    // real error; do not cascade.
    if matches!(from, Ty::Unknown) || matches!(to, Ty::Unknown) {
        return true;
    }
    // ... TY1's existing four cases.
}
```

This is the **implementation's** short-circuit, not a fifth semantic case. The keystone [`assignable`](type-representation.md#the-assignability-relation) still lists four cases — the language's model. `Unknown` is a checker-internal sentinel; it has no source spelling.

Composites are **absorbing**: any composite `Ty` that would contain `Ty::Unknown` collapses to `Ty::Unknown` at construction:

- `Ty::union([…, Unknown, …])` → `Unknown` (overrides TY1's normalization for this one input).
- `Ty::Nominal { args: […, Unknown, …] }` → `Unknown`.
- `Ty::Fn { params: […, Unknown, …], ret }` → `Unknown`; same if `ret == Unknown`.

The invariant: `Unknown` only ever appears at the *top* of a `Ty`, never nested. The one short-circuit in `assignable` is then sufficient — a downstream consumer that sees a non-`Unknown` `Ty` can trust every nested slot is real.

Distinct from `Nothing`, which TY1's `Ty::union` *drops* (adds no inhabitant), `Unknown` *absorbs* (poisons the union — the upstream error is reported, and downstream cannot ascribe partial structure to the result).

`Ty::Unknown` is the entry for an `Unsupported` expression, an unresolved `Ref`, an unresolved type-position, a not-yet-supported `TypeRef` shape, and a `Let { binder: None }`'s value (the entry exists for the value, but no local is bound).

### The `TypeckResults` side-table

One per body. The shape:

```rust
pub struct TypeckResults {
    pub types:  HashMap<ExprId,  Ty>,
    pub locals: HashMap<LocalId, Ty>,
}
```

- `types` is **total** over the body's `ExprId`s after the walk — every node has an entry, possibly `Ty::Unknown`. Absence is a bug, not "didn't infer."
- `locals` records the inferred or annotated type of each `let`-bound `LocalId`, populated as the walk descends through `Let` statements; parameters are seeded from the function's lifted signature before the walk starts.

The body itself stays immutable (the contract [N6](../resolution/N6-hir-lowering.md) established). The runtime ([R-cascade](../runtime/README.md)) and effect-graph (`ck_effects`) consume this side-table alongside the `Body`.

### Diagnostic shapes

Every code carries one primary span, an optional secondary, and a templated message naming the offending types in display form. (`Ty`'s display form is a small `impl Display` TY2 adds — qualified paths for nominals, the keyword for primitives, `A or B` for unions, `Fn(A) -> B` for function types, `Nothing` / `Unit` / `_` for the bottom / unit / unknown.)

| Code | Primary | Secondary | Message template |
|---|---|---|---|
| **E0701** | the call's argument-list span (or the call's `()` if empty) | the callee's declaration name | "expected *N* argument(s), found *M*" |
| **E0702** | the offending argument expression | the parameter's annotation in the callee declaration | "argument has type `S`, parameter declared with type `T`" |
| **E0703** | the trailing expression of the body | the function's `-> Ret` segment | "trailing expression of `-> T` body cannot have type `S`" |
| **E0704** | the callee expression | the callee's binding site (a local's `let`, or the item's declaration) | "expected a function, found `S`" |

`Ty::Unknown` on either side of an assignability check produces **no** diagnostic — the fail-soft short-circuit fires first. Same for `Unknown` appearing as the callee type in a `Call` (no `E0704` cascade).

Argument-count granularity: **one** `E0701` per call ("expected 2, found 3"), not one per surplus/missing arg — same shape as [N5](../resolution/N5-header-impl-matching.md) and the resolver's other N-vs-1 mismatches.

### Where this leaves the side-table

After TY2, every `ExprId` in every walked body has a `Ty` (possibly `Ty::Unknown`). The side-table is the contract the runtime and the effect-graph consume: when [the executor R-cascade](../runtime/README.md) walks a typed body, every reference and every call has a type the executor can dispatch on; when [`ck_effects`](../../effect-rows.md) walks the same body, every call has a callee type whose declared row is reachable.

## What's open

These questions are local to TY2 — answers shape the slice's code, but do not disturb the keystone design docs. Each is recorded with its lock for future reference.

- **`Ty::Unknown` sentinel.** Add a variant to `Ty` (and teach `assignable` to make it vacuous on both sides), or carry "unresolved" as a flag in the side-table? **Locked (2026-05-28): variant.** Adding `Ty::Unknown` mirrors how compilers conventionally carry an "error type"; keeps the side-table uniform (one `HashMap<ExprId, Ty>`, no parallel "unresolved" flag); lets `assignable` short-circuit cleanly. Composites involving `Unknown` collapse to `Unknown` at construction (see [`Ty::Unknown`: the absorbing fail-soft sentinel](#tyunknown-the-absorbing-fail-soft-sentinel)).
- **Block type when the tail is `Nothing`.** Does the block synthesize `Unit`, `Nothing`, or the tail's type? **Locked: synthesize `Nothing`.** `Nothing` is the [stack-termination marker](type-representation.md#the-ty-representation): a block whose trailing expression terminates on every reachable path *itself* terminates, so its type is `Nothing`. Synthesizing `Unit` would falsely suggest the block returns a value; case 3 of `assignable` then makes the `Nothing` block satisfy any expected type without an extra rule.
- **Numeric literal default vs. width inference.** When a bare literal `0` lands in a slot that expects a fixed width, what should happen? **Locked (2026-05-28, superseding the earlier "pick `Int`" lock): the bare literal *always* synthesizes its default (`Int` / `F64`); the fixed-width slot is satisfied only by the letter-form coercion at the literal site (`0::u16`, §1b — no angle brackets).** This is the [synthesis-only inference lock](inference.md#the-one-mode) cashed out at the literal: there is no checking-mode propagation that would let a slot's type reach into the literal's synthesis. Width-narrowing-as-inference is removed; the user writes the width explicitly when needed.
- **`Let { binder: None, value }` (compound pattern not yet lowered).** Type the RHS or surface a "pattern not yet supported" `Ty::Unknown`? **Locked (2026-05-28): type the RHS, skip the binding step silently.** The compound-pattern decompose is a later N-slice; TY2 does not need to know about it. The value still gets a `TypeckResults.types` entry (the side-table stays total); no `LocalId` is bound (because none was allocated by N6).
- **E0703 framing — distinct code from the assignment-mismatch?** **Locked (2026-05-28): distinct code.** "Trailing expression of `-> Unit` body cannot have type `Int`" reads better than the generic "`Int` is not assignable to `Unit`," and the spans differ (the trailing expression is the primary, not a call argument) — the [error-quality principle](../../errors.md) wins over registry-economy. Cost: one more code in the [E07xx block](../08-diagnostics.md#the-code-block-scheme). **Folded into E0722 (2026-06-04, TY8c):** the distinct-code argument held, but TY8 generalized the surface check to *every* return (explicit `return`, trailing expression, match/if arm), so the trailing-expr check became one case of [E0722](TY8-or-surface-and-panic-payloads.md) rather than its own code. The error-quality message survives verbatim under the new number; the E0703 row is retired (the `E0402`→`E0302` precedent).
- **Where the function-signature `Ty` is built.** Per-call lazy, or eager pre-pass? **Locked (2026-05-28): eager pre-pass for `fn` / `const` / `op` signatures; lazy for everything else (`let`-annotations, etc.).** Signatures are the one forward-reference TY2 needs; the [`lift_signatures` pre-pass](#what-lift_signatures-lifts) mirrors N2's shape and makes the per-body walk cheap.
- **Argument-count diagnostic granularity.** One `E0701` per call, or one per surplus/missing arg? **Locked (2026-05-28): one per call.** Mirrors the resolver's N-vs-1 mismatch shape; the user sees one clear "expected *N*, found *M*" rather than a list of per-arg errors that all derive from the same call-site disagreement.
- **Literal-range diagnostic code.** When a letter-form coercion ascribes a fixed-width type that the literal value cannot represent (`300::u8`), what code fires? **Open:** the diagnostic code lands with the slice that ships the first coercion-on-numeric-literal fixture — same precedent as deferring `E0705` to TY6 (see [Deferred to later slices](#deferred-to-later-slices)). Note: the *width-narrowing-as-inference* path the original TY2 question worried about is gone (the [synthesis-only lock](inference.md#the-one-mode) made bare-literal-against-fixed-slot a hard error); the only path to a fixed-width value is the letter-form coercion at the literal, so the range check lives there.

## Deferred to later slices

- **`E0705`** (unannotated `let` whose RHS is `[]`) — lands with [TY6](TY6-construction-and-projection.md), the slice where empty list/map literals first lower into HIR. Registering codes that no slice fixture exercises bloats the registry; the code lands where its trigger lives.
- **Generics and turbofish** ([TY3](TY3-generics-and-instantiation.md)) — calls of `fn map<A, B>(…)` will need `Ty::Var` instantiation; TY2 lifts a generic param's type to `Ty::Unknown` and the call types vacuously until TY3.
- **Constraints** ([TY4](TY4-constraints-and-coherence.md)) — a call whose callee declares `where T is Trait` checks the bound at TY4.
- **Method-sugar** ([TY5](TY5-method-call-sugar.md)) — `p.show()` is not yet an HIR form; TY2 types only the canonical `path(args)` call.
- **Record / list / map literals** ([TY6](TY6-construction-and-projection.md)).
- **`match` and narrowing** ([TY7](TY7-exhaustive-match-and-narrowing.md)).
- **`or`-surface returns and panic payloads** ([TY8](TY8-or-surface-and-panic-payloads.md)) — TY2 types a `-> T` declared-return; `-> T or E` widens to a union (the lift produces a union `Ty`), but the per-arm exhaustiveness check is TY8.
- **`const` initializers with no explicit annotation** — gated on [const evaluation rules](../../open-questions.md#25-const-evaluation-rules).
