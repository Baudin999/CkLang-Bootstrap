# C2 — the provider table

**Slice goal.** Build the project-global **provider table**: a map from each
effect to the provider modules that `provide` it, each provider carrying its
operation-name → implementing-`fn` map. This is the *resolve side* of the
effect→provider binding — the table the call-site resolution pass ([C4](#what-c2-does-not-do))
will consult — and it is the **provider analogue of the [effect-uniqueness
pass](#relationship-to-n2) (N2)**.

It is one of [the two deferred walls](README.md#the-two-deferred-walls)
(provider / capability binding) opening up: the *table* lands now; *which
provider binds* at a call site stays deferred to runtime **R6** ([effects.md ·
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

- **It does not resolve which provider wins.** That is **C4** (call-site
  dispatch). Per [effects.md](../../effects.md#resolving-an-effect-to-a-provider),
  resolution must never silently pick among several providers: one
  implementation resolves, several need a `config.{env}.ck` tie-break, zero is
  an error. C2 records *all* providers of an effect; the tie-break is C4's.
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
