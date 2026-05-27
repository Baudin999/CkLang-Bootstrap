# N5 — Header/impl matching

| | |
|---|---|
| **Phase** | Body resolution / cross-check |
| **Status** | ⬜ not started, design locked |
| **Depends on** | [N4](N4-qualified-paths.md) |
| **Produces** | the `.ckh` ↔ `.ck` cross-check (E0401 / E0402 / E0403) |
| **Parser prerequisite** | the two-file model — `Name.ckh` + `Name.ck` both parse (landed) |
| **Global slice #** | assigned at landing (the loader interleaves before N4/N5) |

Closes per-module resolution: after `Name.ckh` and `Name.ck` each resolve independently, this slice cross-checks them per [header/impl matching](README.md#headerimpl-matching). Visibility is purely structural (header = public, impl = private), so this cross-check *is* the visibility contract.

## Goal

For each module, verify that header and impl agree:

- every header declaration has a matching impl → else **E0401 header without impl**;
- every impl declaration that should be public (per casing/role rules) appears in the header → else **E0402 impl-public without header**;
- header and impl signatures agree → else **E0403 signature mismatch**, with a precise diff.

## Gating fixture

A header declaration with no impl → **E0401**; a should-be-public impl declaration absent from the header → **E0402**; a header/impl signature divergence → **E0403** rendering the diff.

## Scope

- **In:** header/impl cross-check; the three diagnostics; signature-shape diffing.
- **Out:** full type-level signature equivalence (deferred to the type stage — N5 checks structural shape, not inferred types).

## Blocked on

Nothing. The precise "should be public" role rules driving E0402 (which casing/role combinations oblige a header entry) are refined here, not blocked elsewhere.

## Open questions / to refine

- Exact E0402 trigger set (casing + declaration role). _(refine here)_
