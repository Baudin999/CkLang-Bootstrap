# C2 — the provider table

**Slice goal.** Build the project-global **provider table**: a map from each
effect to the provider modules that `provide` it, each provider carrying its
operation-name → implementing-`fn` map. This is the *resolve side* of the
effect→provider binding — the table the call-site resolution pass ([C4](#what-c2-does-not-do))
will consult — and it is the **provider analogue of the [effect-uniqueness
pass](#relationship-to-n2) (N2)**.

It is one of [the two deferred walls](README.md#the-two-deferred-walls)
(provider / capability binding) opening up: the *table* lands now; *which
provider binds* at a call site for the **sole-implementation** case has since
landed too (see [Call-site interface dispatch](#call-site-interface-dispatch)
below). The remaining **config tie-break** (choosing among two-or-more providers
per environment) stays deferred to runtime **R6** ([effects.md ·
Resolving an effect to a provider](../../effects.md#resolving-an-effect-to-a-provider)).

## Gating fixture — the diagnostic that fires

A `mod X provides E` whose `E` names no effect declared anywhere in the build
closure fires **[E0502](../08-diagnostics.md#registry)** (`module `X` provides
unknown effect `E``), primary on the effect reference in the `provides` clause.
Without resolving `E` to an `EffectId` there is no key to file the provider
under, so this detection is intrinsic to building the table.

The clean companion: an `effect Log { … }` plus a `mod StdoutLog provides Log`
whose top-level `fn`s mirror the op names resolves with no diagnostic, and the
table maps `Log`'s `EffectId` to a `StdoutLog` entry whose `info` op points at
`StdoutLog`'s `info` `FnId`.

## What it produces

`ck_resolve::collect_project_providers(modules, linked, effects, interner)`
returns a `ProjectProviders { table, diagnostics }`:

- `ProviderTable` — `EffectId → [ProviderEntry]`, providers in module-walk order.
- `ProviderEntry { module: ModuleId, name: Symbol, ops: HashMap<Symbol, FnId> }`
  — one provider, its handle + name, and the operation-name → implementing-`fn`
  map.

The pass walks each module's `mod Name provides Effect` header (the slice-28
`ProvidesClause`, read through the new `ck_syntax::ModuleHeader::provides()`
accessor), resolves the effect name against the `ProjectEffectTable` (N2), then
matches each of that effect's operation names to the like-named top-level `fn`
in the provider's linked scope (L3–L4).

Like N2 it is **loader-agnostic** — it consumes a `ModuleSource` set, never
discovers files — and front-loaded: it depends only on the effect table and the
linked module table, both already built before per-module body resolution.

## Relationship to N2

| | N2 — effects | C2 — providers |
|---|---|---|
| Walks | every `effect Name { … }` | every `mod X provides E` |
| Builds | `ProjectEffectTable` (name → `EffectId` + ops) | `ProviderTable` (`EffectId` → providers + op `fn`s) |
| Diagnostic | **E0501** (effect declared twice) | **E0502** (`provides` names an unknown effect) |
| Stance | loader-agnostic, front-loaded | loader-agnostic, front-loaded |

## What C2 does NOT do

- **It does not resolve which provider wins among several.** Per
  [effects.md](../../effects.md#resolving-an-effect-to-a-provider), resolution
  must never silently pick among providers: one implementation resolves (this
  *has* landed — [Call-site interface dispatch](#call-site-interface-dispatch)),
  several need a `config.{env}.ck` tie-break (deferred), zero is an error. C2
  records *all* providers of an effect; the multi-impl tie-break stays out of C2.
- **It does not check signature coherence.** Matching a provider `fn` to an op
  is by **name** only at C2 — a provider missing an op simply omits it from its
  `ops` map (not an error here). Verifying every op is present and every
  signature mirrors the contract (including overload shapes) is a deferred
  "make it awesome" slice.

## The provider it is exercised against

The stdlib unit ships `mod StdoutLog provides Log`
(`tests/corpus/stdlib/StdoutLog.ck`) — a production provider of the locked
[`Log`](../../stdlib/effect_log.md) effect, six ops (`trace`/`debug`/`info`/
`warn`/`error`/`fatal`, each `(msg: String) -> Unit`) as top-level `fn`s with
stub bodies (the real fd-1 write is a later native-leaf concern). A provider
module needs **no `.ckh` header** — the effect contract *is* the header
([modules.md](../../modules.md#provider-modules-mod-name-provides-effect)) — so
it is a single self-specifying `.ck` file. It reconciles clean in the corpus
`stdlib` closure (no `trap.md` entry).

## Call-site interface dispatch

**Status: landed (sole-impl); config tie-break deferred.** The table C2 builds is
now *consumed* at compile time to bind an **interface** call to a provider `fn`.
A concrete call (`StdoutLog::info(…)`) already resolved straight to its `fn`
([`Resolution::Item(Fn)`]); an interface call (`Log::info(…)`) resolves only to
the effect operation ([`Resolution::Op(OpId)`]), and the binding to a provider is
a **compile-time DI** decision the driver (`ck_driver`) makes — it owns the
provider table, and `ck_lower` must not depend on `ck_resolve`, so the resolved
`OpId → FnId` map is threaded down to codegen (`ck_lower::codegen::OpDispatch`,
alongside the existing `IntrinsicTargets`).

For each interface op a body calls, the driver runs the locked tree-search
([effects.md](../../effects.md#resolving-an-effect-to-a-provider)):

1. `OpId → (EffectId, op-name)` via the interner's [`ck_hir::OpData`] (an op
   carries a back-pointer to its parent effect);
2. tree-search the provider table for that `EffectId`:
   - **exactly one** provider implementing the op → use its `FnId`;
   - **zero** providers (or a sole provider not implementing the op) →
     **[E0503](../08-diagnostics.md#registry)** (interface has no implementation);
   - **two or more** providers → **[E0504](../08-diagnostics.md#registry)**
     (ambiguous; config selection is not implemented yet, so an error for now).

The resolved `FnId` then flows into the **same** intrinsic-call lowering a
concrete provider call already uses (`FnId → (module, op) → floor symbol`, e.g.
`StdoutLog::info → ck_rt_write_stdout`), so the two call forms converge on one
target map and codegen never picks a provider. `Log::info("hi")` in a `fn main`
thus dispatches to its sole provider `StdoutLog` and prints — proven end-to-end
by `ck_driver/tests/log_interface_run.rs` (two literals through `ckc run`). The
**config tie-break** for the 2+ case (`config.{env}.ck`'s `Effect <- Provider`)
is the remaining deferred slice (runtime **R6**); `config.dev.ck`'s
`Log <- StdoutLog` is *not* consumed — `Log` resolves here only because
`StdoutLog` is its sole provider.

[`Resolution::Item(Fn)`]: ../../../src/rust/crates/ck_hir/src/expr.rs
[`Resolution::Op(OpId)`]: ../../../src/rust/crates/ck_hir/src/expr.rs
[`ck_hir::OpData`]: ../../../src/rust/crates/ck_hir/src/lib.rs
