# N3 — Local & item scope resolution

| | |
|---|---|
| **Phase** | Body resolution |
| **Status** | ⬜ not started, design locked (one micro-decision lands here — see below) |
| **Depends on** | [N1](N1-hir-symbol-table.md) (HIR + symbol table) |
| **Produces** | `LocalId` resolution; the block + item scope levels |
| **Parser prerequisite** | expressions / statements / patterns / lambda / `for` (slices 10–24, all landed) |
| **Global slice #** | #32 (assignable now) |

The bulk of per-module body resolution: every identifier reference inside a body resolves to its binder, walking the inner two levels of the [scope stack](README.md#scope-stack).

## Goal

Resolve references against the **block** scope (`let`, function/lambda parameters, pattern bindings, `match`-arm bindings, `for` bindings) and the **item** scope (trait generics, actor `state` fields, actor `const`s, `impl` `self`), assigning each local binder a `LocalId`. An unresolved reference is diagnosed, not fatal (per the front-end "no phase fails fatally" rule).

## Gating fixture

A reference resolves to the correct binder; an unknown identifier is diagnosed (**E03xx**, code TBD); a shadowing case behaves per the decision below.

## Scope

- **In:** block + item scope resolution; `LocalId` assignment; unknown-identifier diagnostics.
- **Out:** cross-module qualified paths (N4); method-call sugar (deferred wall — needs types).

## Blocked on

One micro-decision, resolved **as part of this slice**: **same-scope shadowing — error or allow?** ([README · open questions](README.md#open-questions)). Shadowing of stdlib/primitives is already locked as an error; this is only about same-scope re-binding inside nested blocks. Small design conversation; does not block N1/N2.

## Open questions / to refine

- The shadowing rule (above) — pick error vs. allow, then encode it as a gate.
- _(refine here)_
