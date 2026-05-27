# N4 — Module & cross-module paths

| | |
|---|---|
| **Phase** | Body resolution |
| **Status** | ⬜ not started, design locked (one open item bounds it — see below) |
| **Depends on** | [N3](N3-local-scope-resolution.md), [N1](N1-hir-symbol-table.md) |
| **Produces** | qualified-path resolution; kind-checking; privacy |
| **Parser prerequisite** | path expressions + turbofish (slices 10, 24, landed) |
| **Global slice #** | assigned at landing (the loader interleaves before N4) |

Resolves every fully-qualified cross-module reference (`Net::Tcp::Socket`, `Parser::split::<Int>`) per the [cross-module rules](README.md#cross-module-references). No `use` imports exist, so every cross-module reference reaches here.

## Goal

Split a `::` path, anchor its first segment to a visible top-level module, narrow each subsequent segment (nested module → item → `data` variant → effect operation), kind-check the final segment against its grammar position, and enforce structural privacy.

## Gating fixture

A wrong-kind reference (type-like in value position or vice versa) → **E0303**; a private impl-only declaration reached from outside → **E0302**; a valid qualified path resolves to the right handle. (Module cycles are caught upstream by the [linker](../module-system/README.md), **E0601**; N4 walks the acyclic graph.)

## Scope

- **In:** `::` segment narrowing; kind-checking (type vs value position); structural privacy (E0302); unresolved-module (E0301).
- **Out:** module-cycle detection (E0601 — moved upstream to the [linker](../module-system/README.md)); header/impl matching (N5); method-call sugar (deferred wall).

## Blocked on

Bounded by one open item: **cross-module visibility of `data` / `record`** beyond direct dependents (graph-proximity vs. flat public namespace, [README · open questions](README.md#open-questions)). N4 resolves direct-dependent visibility and **points and stops** where the open rule would extend reach — it does not pick the rule.

## Open questions / to refine

- The `data`/`record` cross-module visibility rule (above).
- _(refine here)_
