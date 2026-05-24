# N2 — Effect-uniqueness pass

| | |
|---|---|
| **Phase** | Foundation (project-global) |
| **Status** | ⬜ not started, design locked |
| **Depends on** | [N1](N1-hir-symbol-table.md) (the `EffectId` interner) |
| **Produces** | the `ProjectEffectTable` (`EffectName → EffectId` + operation surface) |
| **Parser prerequisite** | effect declarations (slice 26, landed) |
| **Global slice #** | #31 (assignable now) |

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

## Open questions / to refine

- _(refine here)_
