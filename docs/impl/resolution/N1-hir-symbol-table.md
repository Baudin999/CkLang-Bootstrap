# N1 — HIR + handle interner + symbol table

| | |
|---|---|
| **Phase** | Foundation |
| **Status** | ⬜ not started, design locked |
| **Depends on** | — (first resolution slice) |
| **Produces** | HIR node shape; the handle interner; the per-module symbol table |
| **Parser prerequisite** | top-level declarations — `record`/`data`/`fn`/`trait`/`impl`/`const`/`effect`/`test`/provider/`actor` (slices 5–9, 25–29, all landed) |
| **Global slice #** | #30 (assignable now — name resolution is the next stage) |

The foundation of the [name-resolution cascade](README.md#the-slice-cascade): the data substrate every later slice resolves *into*. Deliberately lands no body resolution — just the HIR shape, the interner, and the symbol table that makes intra-module forward references work.

## Goal

1. Define the **HIR** as a typed tree paralleling the AST, with identifier references replaced by typed handles (see [HIR after resolution](README.md#hir-after-resolution)).
2. Land the **handle interner** for every handle kind (`ModuleId`/`TypeId`/`TraitId`/`FnId`/`ConstId`/`FieldId`/`EffectId`+`OpId`/`LocalId`); equal handles compare equal in O(1).
3. Build the **per-module symbol table** by collecting every top-level declaration in the header and impl *before* resolving any body — this is what makes [forward references within a module](README.md#forward-references) unrestricted.

## Gating fixture

A module with `record` / `data` / `fn` / `const` declarations builds a complete, queryable symbol table; a duplicate top-level declaration name is rejected (E-code TBD, registered in `08-diagnostics.md`).

## Scope

- **In:** HIR node types; the interner for all handle kinds; symbol-table construction over header + impl; duplicate-top-level-name detection.
- **Out:** body / reference resolution (N3+); the effect-uniqueness pass (N2); cross-module paths (N4).

## Blocked on

Nothing. The interner *backing* — a plain interner now vs. a salsa-style query in `ck_db` later — is a build decision deferred to `ck_db`; N1 ships a plain interner and the query layer wraps it when `ck_db` is built.

## Open questions / to refine

- Whether HIR is a fresh tree or an overlay keyed on AST node ids (affects span retention + incrementality). _(refine here)_
- Same-scope shadowing is **not** decided here — it lands in [N3](N3-local-scope-resolution.md).
