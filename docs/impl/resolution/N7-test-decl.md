# N7 — Test declarations and the bundled-test-block

**Status:** ✅ landed (global slice **#44**). The two effect-context surfaces of N7's gating fixture are wired through the front-end: top-level `test fn` (a [`DeclHead::Test`](../../../src/rust/crates/ck_syntax/src/ast.rs) projection in `ck_syntax`, allocated as a regular `FnId` carrying a [`FnKind::Test`](../../../src/rust/crates/ck_hir/src/lib.rs) marker on `FnData`, body lowered via the N6 path verbatim) and the effect-internal `test { … }` block (`ck_resolve::test_blocks::resolve_effect_test_block`: per-test-block-item scope via [`BodyResolver::push_outer_bindings`](../../../src/rust/crates/ck_resolve/src/bodies/mod.rs), with **E0305** on duplicates and the new **E0307** on actor-only slots). The actor-context `test { … }` slot reuses this same lowering when [N8](N8-actor-decl.md) lands — N7 is the load-bearing reuse.

> The bundled `test { … }` block has **one shape**, used in two contexts (effect and actor); `test fn` is **one method** at the module level. N7 lands the one machinery that lowers all three; [N8 (actor decl)](N8-actor-decl.md) and existing effect handling consume it without re-deciding it.

## Goal

1. **Extend the typed AST projection** in `ck_syntax` with `TestDecl` (top-level `test fn`) and `TestBlock` (bundled mock) accessors, and add `TestDecl` to the `DeclHead` enum so `collect_file_decls` reaches it.
2. **Register `test fn Name(…)`** as a module-level item — a `FnId` carrying a `kind: Test` marker (test fns participate in the flat top-level namespace, so [E0304](../08-diagnostics.md#registry) catches duplicates without a new code). Test fns are ordinary fns with one extra discriminant; the test runner consumes the marker to know which fns it should run.
3. **Lower a `test fn` body** to an owned [`Body`](N6-hir-lowering.md) via `lower_body`. The fn-shaped signature reuses [N6](N6-hir-lowering.md) verbatim. The fn's *effect-typed parameters* (`(l: Log)` in the [greeter corpus](../../../tests/corpus_test_run/greeter/Main.ck)) resolve as ordinary type references to effect handles — the auto-DI binding to a mock provider stays [deferred to runtime R6](../runtime/R6-mocked-effects.md), per the [provider-binding deferred wall](README.md#the-two-deferred-walls).
4. **Lower a `TestBlock`** — same machinery whether it appears inside an `effect` declaration (current gap: N1/N2 collect the effect but never resolve its `test { … }`) or inside an `actor` declaration (the slot N8 will consume). The block's members:
   - `state { f: T = expr, … }` — each field becomes a [`FieldId`](N1-hir-symbol-table.md) in the test block's item scope, with a mandatory initializer expression lowered via N6.
   - One or more operation bodies — each a `FnDecl` whose body lowers as an ordinary fn body; the test op's body is the mock implementation of the surrounding effect's (or actor's slot's) operation surface.
   - `seed fn Name(…)` test-only helpers — registered as fn items inside the test block's scope, lowered via N6. They are only visible inside that test block (a setup-helper carve-out, [effects.md · The test block](../../effects.md#the-test-block)).
5. **Build the per-test-block item scope** — `state` fields, `seed fn`s, and the op bodies share one flat namespace inside the block; same-scope duplicates fire **E0305** ([N3](N3-local-scope-resolution.md)). Bare-name lookup inside an op body walks block → test-block-item → enclosing-decl-item (effect or actor) → module → … per the standard [scope stack](README.md#scope-stack).
6. **Reject actor-only slots inside an effect's `test { … }` block.** The parser superset-accepts `Spawn` / `Receive` / `Despawn` tokens in any test block (per the [slice-27 parser comment](../../../src/rust/crates/ck_parser/src/test_decl.rs) — "that an actor (not effect) block carries them is a semantic check"). N7 enforces the rule: an effect's test block must contain only `state` / `fn` / `seed fn` members. A `Spawn` / `Receive` / `Despawn` slot inside an effect's test block fires **E0307 actor-slot in effect test block**, naming the offending keyword and pointing at the enclosing `effect` declaration.

## Gating fixture

The two-context coverage from the corpus:

- **`test fn` at module level.** The [greeter's](../../../tests/corpus_test_run/greeter/Main.ck) `test fn greet_uses_the_name(l: Log) { greet("Vincent") … }` registers as a `FnId` with `kind: Test`, body lowers via N6, the parameter `l: Log` resolves to the `Log` effect (its mock binding deferred), and references to `greet` inside the body resolve to the module-level `fn greet`.
- **`test { … }` inside an effect.** A stdlib-style `effect Foo { fn op(…) -> Bar  test { state { … } fn op(…) { … } } }` resolves the test block's `state` fields and `op` body; the body's references to the state fields hit the test-block-item scope.
- **`test { … }` inside an actor.** Once [N8](N8-actor-decl.md) lands, the actor's `test { … }` slot lowers via the *same* N7 path. N7's gating fixture stays at the first two contexts; the actor-context coverage is N8's responsibility (and is the load-bearing reuse this slice enables).
- One new diagnostic code: **E0307** — actor-slot (`spawn` / `receive` / `despawn`) inside an effect's `test { … }` block. Goldens: `effect_test_block_with_actor_slot.cktest` for the error case; the clean fixtures above for non-errors. Duplicate top-level test fn → E0304; duplicate state field / seed fn / op inside a test block → E0305 (no new code).

Goldens go under `tests/resolve/`: `test_fn_top_level.cktest`, `effect_test_block.cktest`, `effect_test_block_with_actor_slot.cktest`.

## Scope

- **In:** `TestDecl` (top-level) and `TestBlock` (bundled mock) — the lowering, the per-test-block item scope, the `state` / `seed fn` / op-body registration; the **E0307 actor-slot-in-effect-test-block** rejection; the projection invariant ([every node spanned](N6-hir-lowering.md#the-projection-invariant)) holds uniformly. **`seed` is a hard keyword** (locked 2026-05-28; lexer/parser code change pending) — the parser enforces the literal `seed` modifier, so N7 needs no literal-text check.
- **Out:** auto-DI binding of effect-typed parameters to mock providers ([deferred to runtime R6](../runtime/R6-mocked-effects.md)); the *runtime* behavior that wires `Testing::trap` and runs the test ([compiler-level-testing](../../compiler-level-testing.md), [T1+](../runtime-testing/README.md)); the actor-internal `test { … }` slot's *consumer wiring* (its enclosing-decl-item scope is N8's; N7 only provides the block-lowering machinery N8 reuses).

## Design

### One TestBlock, two contexts

The parser comment in [`syntax_kind.rs`](../../../src/rust/crates/ck_lex/src/syntax_kind.rs) says: "`test { TestMember* }` — the bundled mock block inside an `EffectDecl` (and, from slice 29, an actor) body." The block's structural shape is identical across the two contexts; the parser already reuses the same production. N7 carries that uniformity into the resolver / HIR — one lowering path, two callers. **The only context-specific thing is the enclosing-decl item scope above the test block** (an effect contributes its op signatures and any generics; an actor contributes its state, root consts, helpers, slot fns — landed by [N8](N8-actor-decl.md)); the test block's *own* members lower the same way in both.

### `test fn` is a single method with one marker

A `test fn Name(params) -> Ret effect …? { body }` is structurally an ordinary `fn` decl. The `test` keyword wraps it ([slice-27 comment](../../../src/rust/crates/ck_lex/src/syntax_kind.rs): "the same `fn` as any other function, prefixed by the `test` keyword"). N7 records that wrapping by setting a `kind: Test` marker on the `FnId`. Every other accessor (`Param::ty()`, `FnDecl::return_type()`, `FnDecl::effect_clause()`) reuses the existing AST projection unchanged. Body lowering is N6 verbatim.

### The test-block item scope

Inside a `TestBlock`, lookup adds one frame between block and the enclosing decl: the test block's `state` fields, `seed fn`s, and op fns share one flat namespace (uniform with [N1's flat top-level namespace](N1-hir-symbol-table.md#the-per-module-symbol-table)). A bare reference inside an op body resolves block → test-block-item → enclosing-decl-item (effect ops + generics, or actor state/consts/helpers/slots) → module → project-effects → stdlib → primitives. The [N3 shadowing rule](N3-local-scope-resolution.md#the-shadowing-rule) (lexically-closest-wins, silent) applies uniformly across the new level.

### Effect parameters are deferred-DI but typed now

A `test fn greet_uses_the_name(l: Log)` declares `l` as a parameter typed `Log` — an effect handle. The resolver treats this exactly the same as any effect reference at a parameter position: `Log` is resolved to its `EffectId` via [N4](N4-qualified-paths.md), the parameter is a `LocalId` typed `Log` (where `Log` here is the effect-as-handle, not a concrete value type). What the test runner *binds* this parameter to (the production provider, the bundled mock, or a user-supplied test provider) is the [provider-binding wall](README.md#the-two-deferred-walls) — locked algorithm, deferred *implementation*. N7 stops there.

### No new diagnostic code

Duplicates already fire under the locked codes:
- Two top-level `test fn` with the same name → **E0304** (flat top-level namespace).
- Two `state` fields, `seed fn`s, or op bodies of the same name inside one `test { … }` → **E0305** (same-scope duplicate binding, applied to the test-block item scope).
- An unresolved reference inside a test body → **E0301** (N3).

N7's gating fixture is structural: bodies round-trip to owned HIR, scopes contain the right items, references resolve. No new code reserved.

## What's open

- **Should `test fn` get its own `TestFnId` handle?** Or keep it as a regular `FnId` with a `kind: Test` discriminant? **Lean: `FnId` + discriminant.** Test fns participate in the same machinery as other fns (signatures, bodies, effect rows); the marker is one bit, not a separate substrate. The test runner reads the marker to filter.
- **`seed fn` execution order — declaration order, or all-before-body-once?** The semantic is "runs first to seed the state" — but with multiple `seed fn`s in one test block, do they run in declaration order, or is "first" treated as a single bucket (parallel/unordered)? *Lean: declaration order — matches the user's "indicator of precedence" framing, and is the only thing a determinism-by-replay model can support. Same answer for the actor's `test { … }` block.*
- **The `seed fn` member scope.** Visible only inside the enclosing `test { … }` block, per [effects.md](../../effects.md#the-test-block). Does N7 enforce that lookup boundary (a `seed fn` is not visible from sibling test blocks), or is it captured by the per-test-block item scope falling out automatically? *Lean: automatic — the test-block scope is local to one block; sibling test blocks have their own.*
- **Mandatory `test { … }` on every `effect` declaration.** Per [actors.md / effects.md](../../effects.md#the-test-block), every effect must declare a `test { … }`. The parser doesn't enforce this (it accepts effects with or without). **Open: N7 enforces it, or a later pass does?** *Lean: N7 — the resolver already walks every effect declaration; checking "has at least one `TestBlock` child" is one structural check. A new code (E0308?) would name the omission.*
- **Test-only helper `fn`s inside an effect's `test { … }`** beyond `seed fn` — are ordinary `fn` declarations inside a test block legal? Per the parser comment they are (members include "operation bodies (full `FnDecl` nodes — a test op has a body)"). Each `fn` in the test block is an *operation implementation*, not a helper; helpers are the explicit `seed fn` form. *Lean: enforce — a `fn` inside a `test { … }` must match one of the enclosing effect's declared op signatures (or an actor slot's signature). A `fn` with no matching op is a yet-uncoded diagnostic (defer to a TY-stage check).*

## How this updates the cascade

When N7 lands: add its row to the [cascade table](README.md#the-slice-cascade), assign its global number in [../slices.md](../slices.md) (in landing order). No new diagnostic code to register. The effect-internal `test { … }` coverage closes a gap N1/N2 left ("an `effect Foo { test { … } }` was collected but its block stayed unresolved"); N7's landing changes nothing about the effect-collection contract, only completes the body-resolution side.
