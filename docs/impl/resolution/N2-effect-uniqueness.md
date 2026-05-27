# N2 — Effect-uniqueness pass

| | |
|---|---|
| **Phase** | Foundation (project-global) |
| **Status** | ✅ landed — `ck_hir` effect/op arenas, the `ck_syntax` `EffectDecl`/`EffectOp` projection, and the loader-agnostic `collect_project_effects` pass (`ProjectEffectTable` + **E0501**), wired front-loaded into `ck_cktest::render` with golden fixtures (see [Landed](#landed)) |
| **Depends on** | [N1](N1-hir-symbol-table.md) (the `EffectId` interner) |
| **Produces** | the `ProjectEffectTable` (`EffectName → EffectId` + operation surface) |
| **Parser prerequisite** | effect declarations (slice 26, landed) |
| **Global slice #** | #31 |

The front-loaded, project-global pass that runs *before* any per-module resolution. Full mechanics: [README · the effect-uniqueness pass](README.md#the-effect-uniqueness-pass).

## Goal

Walk every module's AST in the dependency closure, collect every `effect Name { … }`, and build the `ProjectEffectTable`. On a name collision, emit **E0501** naming both source locations and keep both registrations marked-conflicting so downstream stages do not cascade. This is **pure duplicate detection** — independent of provider binding (one of [the two deferred walls](README.md#the-two-deferred-walls)).

## Gating fixture

A duplicate `effect Name` across the dependency closure fires **E0501** naming both locations; a single declaration registers cleanly into the `ProjectEffectTable`.

## Scope

- **In:** closure walk, effect collection, E0501, the `ProjectEffectTable`.
- **Out:** provider/capability binding (deferred wall, R6); type-checking the operation signatures (type stage).

## Blocked on

Nothing for the pass — it is design-locked on **supply-chain security** grounds ([../../effects.md](../../effects.md), project-cklang memory). Standard-effect *fixtures* (`Log`, `Net`, `Time`, …) wait on todo #7; user-defined effects need nothing further.

## Landed

Four changes, behind the day-1 quality gates (fmt + clippy `-D warnings` + the full test suite):

1. **Substrate** (`ck_hir`) — `EffectData` / `OpData` and their arenas, with `alloc_effect` / `alloc_op` / `effect_data` / `op_data`. `OpData` carries a back-pointer to its parent `EffectId` (ops are one global arena, per [N1](N1-hir-symbol-table.md#the-interner-two-mechanisms-behind-one-word)).
2. **AST projection** (`ck_syntax`) — `EffectDecl` (`name()` + `operations()`) and `EffectOp` (`name()`), grown demand-driven beside the N1 declaration heads. Deliberately *not* a `DeclHead`: effects do not live in a module's flat namespace — they are project-global.
3. **The pass** (`ck_resolve::effects`) — `collect_project_effects(modules, interner) -> ProjectEffects`. It walks a supplied set of `ModuleSource`s (tree + source), interns each effect and its operations, builds the `ProjectEffectTable` (`name → EffectId`, each effect → its `OpId`s), and emits **E0501** on a recurring name (primary on the duplicate, "first declared here" label on the original; the first registration is kept so `Effect::op` references later resolve to one effect). Operation-name overloads — [the one place CkLang allows them](../../effects.md#overloads--the-only-place-they-are-allowed) — are collected as distinct `OpId`s, never rejected here. The pass is **loader-agnostic**: it consumes the module set it is given and discovers nothing itself.
4. **Harness wiring** (`ck_cktest::render`) — the per-page loop now retains parse trees; resolution runs as two passes over the whole set, effect-uniqueness *first* (front-loaded), then the per-module collect walk. Golden fixtures: `tests/resolve/effect_table.cktest` (two distinct effects register cleanly) and `tests/resolve/duplicate_effect.cktest` (the E0501).

**Why no module loader.** The pass needs the full module *set*, not a dependency *order*, so no topological loader is required (uniqueness is order-independent). The `.cktest` harness supplies the set as its pages; a real on-disk loader will feed the same `collect_project_effects` entry point unchanged. The genuine *cross-file* collision (two modules, two files) is proven by a `ck_resolve` unit test at the data level; the **golden** fixture is single-file because cross-file diagnostic-label rendering is still deferred ([08-diagnostics.md](../08-diagnostics.md)) — a duplicate spanning two files would render its "first declared here" label against the wrong path until that lands.

## Open questions / to refine

- **Standard-effect fixtures** (`Log`, `Net`, `Time`, …) still wait on todo #7; the pass handles them with no further work once their contracts exist.
- **Cross-file E0501 golden** — add a two-page fixture once cross-file diagnostic rendering lands, replacing the data-level unit test's coverage with a golden.
