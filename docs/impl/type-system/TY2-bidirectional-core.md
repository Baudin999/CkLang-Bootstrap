# TY2 — Bidirectional core

**Status:** ⬜ design locked; not started. Depends on [TY1](TY1-type-ir-and-assignability.md) (the `Ty` IR + [`assignable`](type-representation.md#the-assignability-relation)) and on [N6](../resolution/N6-hir-lowering.md) (the owned HIR `Body` this slice walks). Crate: [`ck_types`](../../../src/rust/crates/ck_types/src/lib.rs). Design keystone: [inference.md](inference.md).

TY2 is the first slice that *walks an expression*. It lands the two-mode bidirectional frame — **synthesize** ("what type does this expression have?") and **check** ("does it have *this* type?") — over the small expression set N6 currently lowers: literals, value references, `let` statements, blocks, and calls. Every later slice (TY3–TY8) extends this frame; TY2 establishes it.

## Goal

1. **The check-mode + synth-mode walk** of [`ck_hir::Body`](../../../src/rust/crates/ck_hir/src/expr.rs), keyed by `ExprId`. Results live in a side-table (`TypeckResults` shape — see [README](README.md)), one `Ty` per `ExprId`. The walk is per-function and free of cross-function state.
2. **The synth/check tie rule** from [inference.md](inference.md#two-modes): to check `e ⇐ T`, synthesize `e ⇒ S` and require [`assignable(S, T)`](type-representation.md#the-assignability-relation) — applied at every checking site.
3. **The frame for the current HIR**:
   - `Lit` — literal synthesis: `Int` / `Float` / `Bool` / `Char` per kind; the `Str` case reads the span and splits `""` (synthesizes `EmptyString`) from a non-empty `"…"` (synthesizes `String`), per [type-representation.md](type-representation.md#the-string-and-emptystring-types). In a checking position with a numeric expected width, an `Int` literal range-checks (the [numeric literals](type-representation.md#numeric-types-and-literals) rule).
   - `Ref(Resolution)` — value-reference synthesis from the [resolver's handle](../resolution/N6-hir-lowering.md#what-landed): a `LocalId` reads its declared/inferred type from the local table; an `ItemRef` reads a top-level `fn` / `const`'s declared type; an `OpId` reads the effect operation's signature.
   - `Let { binder, value }` — `let x = e;` synthesizes `e` and binds the `LocalId`; `let x: T = e;` checks `e ⇐ T` and binds with `T` (annotation parsing per the [N6 deferred](../resolution/N6-hir-lowering.md#deferred) — `ck_syntax` needs `LetStmt::ty()`, see below).
   - `Block { stmts, tail }` — types the statements left-to-right (each `Let` extends the local table; each `ExprStmt` types its expression in synthesis mode and discards the type), then types `tail`. A block's type is `tail`'s type, or `Unit` if `tail` is absent (the [`Unit` block rule](../../syntax.md#statements)).
   - `Call { callee, args }` — synthesizes `callee` (must be a `Fn(params) -> ret`), then **checks each `args[i] ⇐ params[i]`**, then the call synthesizes `ret`. Argument count must match; wrong arity is **E0701**, wrong type is **E0702**.
4. **The declared-return frame.** A function body lowers to one `Body`; TY2 types it in check mode against the declared return `Ty`. The trailing-expression rule of the [syntax model](../../syntax.md#statements) falls out: the body's `tail` is checked against the return, and a function declared `-> Unit` whose trailing expression has type `Int` (e.g.) errors via case-1 identity in `assignable`. A `-> Nothing` (a body that always panics) is satisfied by case 3.
5. **The new `E07xx` codes** registered here, the first to ship in the type-system block:
   - **E0701** wrong arity at a call site;
   - **E0702** argument-type mismatch (the cascade-table fixture);
   - **E0703** trailing-expression type does not match declared return (the `-> Unit` case);
   - **E0704** unknown-callee (the callee synthesizes to something that is not a function type — e.g., `let x = 1; x()`);
   - **E0705** unannotated `let` whose RHS is the unpinnable `[]` (the [empty-literal](inference.md#what-is-inferred) inference failure surfaces here for the first time, even though list literals are a later TY6 form — the diagnostic *name* is registered now so it can fire from any later slice).

## Gating fixture

The three from the cascade table, plus the structural baseline:

- `let x = 0;` followed by a reference to `x` synthesizes `Int` (the [default integer](type-representation.md#numeric-types-and-literals)); the side-table records `Ty::Int` against both the `Lit` and the `Ref`.
- A `fn f() -> Unit { 0 }` errors as **E0703**, the primary span on the trailing `0`, message naming both types.
- A `fn double(x: Int) -> Int { … }` called as `double("hi")` errors as **E0702** at the argument; `double()` errors as **E0701** at the call.
- A clean baseline: `fn id(x: Int) -> Int { x }` types with no diagnostics, the side-table assigns `Int` at every node.

Golden fixtures under `tests/types/` (mirrors `tests/resolve/`): `let_infers_int.cktest`, `trailing_expr_unit_mismatch.cktest`, `arg_type_mismatch.cktest`, `arity_mismatch.cktest`, `clean_body.cktest`.

## Scope

- **In:** synth + check over the N6 frame (Lit / Ref / Let / Block / Call); the declared-return check; the five new codes above; the `ExprId`-keyed side-table.
- **Out:** generics and turbofish (TY3); constraints and `where`-bound calls (TY4); method-sugar (TY5 — the call here is the canonical `path(args)` form only); record / list / map literals (TY6); `match` and narrowing (TY7); the `or`-surface, `catch`, `Panic::raise` payload typing (TY8). Lambdas are out — they synthesize a `Fn(…) -> _` per [inference.md](inference.md#two-modes), but no current HIR node lowers a lambda; the frame grows when one does.

## Design

### The two passes are one walk

The "two modes" of [inference.md](inference.md#two-modes) are *one* recursive walk, parameterized by an optional expected `Ty`. A synthesis call passes `None`; a checking call passes `Some(T)`. Returning a `Ty` is unconditional — even check mode returns the synthesized type (after asserting `assignable` against the expected). This keeps the side-table population uniform: one `Ty` per `ExprId`, no "expected vs. actual" pair.

The forms that are checked *directly* against an expected type (lambda body return — later; empty `[]` literal — later; payload-free variant flow — TY3) special-case in their own arm of the walk; the rest fall through the [synth-then-assignable](inference.md#two-modes) tie.

### The `ck_syntax` projection grows

N6 deferred two accessors `ck_syntax` needs before TY2 runs: `FnDecl::param_types()` / `FnDecl::return_type()` (for the declared-return check) and `LetStmt::ty()` (for `let x: T = e`). They are minimal AST projections like the rest — typed wrappers over the CST that return `Option<TypeRef>` per slot. The TypeRef itself needs lifting to a `Ty` (a small recursive walk: a path → a `TypeId` via [N4](../resolution/N4-qualified-paths.md), a `Fn(…) -> …` shape, a union, a generic instantiation — TY3 will grow this further). TY2 lifts only the shapes the current corpus uses.

### The unresolved-reference fail-soft

A `Ref(Resolution::Unresolved)` was already diagnosed by [N3](../resolution/N3-local-scope-resolution.md); TY2 must not cascade a second error. The standard remedy is an internal **sentinel `Ty`** (`Ty::Unknown`) that absorbs into [`assignable`](type-representation.md#the-assignability-relation) without producing a diagnostic. Whether `Unknown` is a real variant of `Ty` or a flag on the side-table entry is the first **open** below.

### Where this leaves the side-table

After TY2, every `ExprId` in a body has a `Ty` (or `Unknown`). The side-table is the contract the runtime and the effect-graph consume: when [the executor R-cascade](../runtime/README.md) walks a typed body, every reference and every call has a type the executor can dispatch on; when [`ck_effects`](../effect-rows.md) walks the same body, every call has a callee type whose declared row is reachable.

## What's open

These are the questions worth resolving before TY2 implementation starts. Each is *local* to TY2 — every one of them can be answered without disturbing the keystone design docs, but every one of them shapes the slice's code.

- **`Ty::Unknown` sentinel.** Add a variant to `Ty` (and teach `assignable` to make it vacuous on both sides — case 0), or keep it out of the IR and carry "unresolved" as a flag in the side-table? **Locked (2026-05-28): variant.** Adding `Ty::Unknown` to the enum mirrors how compilers conventionally carry an "error type"; it keeps the side-table uniform (`HashMap<ExprId, Ty>` with no parallel "unresolved" flag) and lets `assignable` short-circuit cleanly via case 0 (vacuous on both sides).
- **Block type when the tail is `Nothing`.** A block whose `tail` is `Panic::raise(…)` (`Nothing`) — does the block synthesize `Unit`, `Nothing`, or "whatever the tail says"? Per [`assignable` case 3](type-representation.md#the-assignability-relation) it satisfies any expected type regardless of which we pick, but TY2 needs to commit on the synthesis-mode answer. **Locked: synthesize `Nothing`.** `Nothing` is the [stack-termination marker](type-representation.md#the-ty-representation): a block whose trailing expression terminates the actor's stack on every reachable path *itself* terminates the stack, so its type is `Nothing`. Synthesizing `Unit` would falsely suggest the block returns a value; case 3 of `assignable` then makes the `Nothing` block satisfy any expected type without an extra rule.
- **Numeric literal default vs. width inference.** A bare `0` is `Int` and checking against `u16` makes it `u16`. But what about checking against a *union* containing `Int` and `u16` (`let x: Int or u16 = 0`)? **Locked (2026-05-28): pick `Int`.** The default is the way ambiguity already resolves in synthesis, so bringing checking into line keeps one principle, not two. A user who wanted `u16` must annotate at the binding. Width-in-union is a [stdlib-pass numeric primitives](../../stdlib/type_primitives.md) concern; until then, the case does not arise in code that compiles.
- **`Let { binder: None, value }` (compound pattern not yet lowered).** N6 already lowers these as a let-without-binder; TY2 still types the RHS but has no `LocalId` to bind. Skip the binding step silently, or surface a "pattern not yet supported" `Ty::Unknown`? *Lean: type the RHS, skip the binding step. The pattern decompose will land in a later N-slice; TY2 doesn't need to know about it.*
- **E0703 framing — is the trailing-expression error a *distinct* code from the assignment-mismatch?** It is structurally case-2/case-1 fail in `assignable`. **Locked (2026-05-28): distinct code.** "Trailing expression of `-> Unit` body cannot have type `Int`" reads better than the generic "`Int` is not assignable to `Unit`," and the spans differ (the trailing expression is the primary, not a call argument) — the [error-quality principle](../../errors.md) wins over registry-economy. Cost: one more code in the [E07xx block](../08-diagnostics.md#the-code-block-scheme).
- **Where the function-signature `Ty` is built.** Per-call (lazily on a `Ref` to an `ItemRef::Fn`), or eagerly during a project-level pre-pass (mirroring [N2's effect-uniqueness](../resolution/N2-effect-uniqueness.md))? **Locked (2026-05-28): eager pre-pass for `fn` signatures; lazy for everything else.** Signatures are the one forward-reference TY2 needs (a function calls one declared later in the same module), and a small `lift_signatures` pass mirrors N2's shape — runs once, caches into the interner, makes the per-function walk cheap. Other `Ty` lifting (`let`-annotations, etc.) stays lazy at the use site.
- **Argument-count diagnostic granularity.** One `E0701` per call (saying "expected 2 args, found 3"), or one per surplus/missing arg? *Lean: one per call, mirroring how the resolver handles N-vs-1 mismatches.*

## Deferred to later slices

Generics (TY3) — calls of `fn map<A, B>(…)` will need `Ty::Var` instantiation; TY2 rejects an unfixed `Var` at use. Constraints (TY4) — a call whose callee declares `where T is Trait` checks the bound at TY4. Method-sugar (TY5) — `p.show()` is not yet an HIR form. Record / list / map literals (TY6). `match` (TY7) — needed for narrowing and for `or`-surface returns. `or`-surface, `catch`, raise payloads (TY8) — TY2 types a `-> T` declared-return; `-> T or E` widens to a union but the per-arm surface check is TY8.
