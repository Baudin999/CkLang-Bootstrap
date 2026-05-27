# Name Resolution

Maps every identifier in source to a stable, fully-qualified declaration handle. Runs after parsing (with an AST in hand) and produces a name-resolved HIR for the type checker.

This is the **high-level overview**. The slice cascade, the detailed mechanics (scope stack, cross-module paths, header/impl matching, the HIR handle table), and the locked/open design rules all live in [resolution/README.md](resolution/README.md); each slice's refinable spec is its own `resolution/N*.md` file. This doc orients; the subdirectory is where the work happens.

Detailed type inference, constraint solving, and effect-row checking are out of scope here — see [type-system/](type-system/README.md) and the planned `06-effect-graph.md` (tracked under [Planned documents](README.md#planned-documents)).

## Where it sits

```
… → Parser → AST → Loader + Linker → Effect-Uniqueness (project-global) → Name Resolution → Type Checker → …
```

The resolver consumes the AST and emits a HIR in which every reference carries a typed handle (`ModuleId`, `TypeId`, `EffectId` + `OpId`, `FnId`, `ConstId`, `FieldId`, `LocalId`). Subsequent passes work in terms of handles, not strings; source spans ride along on every reference. The [runtime](runtime/README.md) executor only ever evaluates what this stage (and the type checker after it) can already produce typed HIR for — so the resolver widens in lockstep with what the runtime needs to run.

## Two-pass shape

Both passes run over the linked module set the [loader/linker](module-system/README.md) produces — discovery, `.ckh`/`.ck` pairing, the project-global module table, and the dependency graph (with cycle detection, E0601).

1. **The effect-uniqueness pass** — front-loaded, project-global, runs before per-module resolution. Slice [N2](resolution/N2-effect-uniqueness.md); emits **E0501** on a duplicate `effect Name`.
2. **Per-module resolution** — for each module's header and impl, resolve every identifier reference to a declaration. Slices [N3](resolution/N3-local-scope-resolution.md) (local/item scopes) and [N4](resolution/N4-qualified-paths.md) (cross-module paths), built on the HIR + symbol table from [N1](resolution/N1-hir-symbol-table.md), cross-checked by [N5](resolution/N5-header-impl-matching.md).

## The slice cascade

Five slices. N1 (**#30**), N2 (**#31**), N3 (**#32**), and N4 (**#35**) have landed; the linker's [L3 + L4](module-system/README.md) (**#33**, **#34**) landed loader-agnostically between them to give N4 the module table it anchors against. N5 takes its global number at landing. The full table with gating fixtures lives in [resolution/README.md](resolution/README.md#the-slice-cascade):

| # | Slice | Spec |
|---|---|---|
| N1 | HIR + handle interner + symbol table | [N1](resolution/N1-hir-symbol-table.md) |
| N2 | Effect-uniqueness pass (E0501) | [N2](resolution/N2-effect-uniqueness.md) |
| N3 | Local & item scope resolution | [N3](resolution/N3-local-scope-resolution.md) |
| N4 | Module & cross-module paths | [N4](resolution/N4-qualified-paths.md) |
| N5 | Header/impl matching | [N5](resolution/N5-header-impl-matching.md) |

## The two deferred walls

"Full" name resolution stops at two points that no current work removes — detailed in [resolution/README.md](resolution/README.md#the-two-deferred-walls):

1. **Provider / capability binding (the DI graph).** Slice 29 dropped per-actor `uses { … }` for a callee-driven model. The binding *algorithm* is now settled (concrete-provider-or-interface + tree-search + a `config.{env}.ck` tie-break — see [resolution/README.md](resolution/README.md#the-two-deferred-walls) and [../effects.md](../effects.md#resolving-an-effect-to-a-provider)); only its *implementation* is deferred, to runtime **R6**. The resolver still resolves effect *references* to `EffectId + OpId`; only *which provider binds* is deferred.
2. **Method-call sugar** (`p.show()` → `Show::show(p)`) needs type info — it interleaves with the type checker.

## What's locked / what's open

The locked language rules the resolver implements (structural visibility, no `use` imports, project-global effect uniqueness, the four-symbol grammar) and the open items that gate parts of it (`const` evaluation, stdlib scope contents, cross-module `data`/`record` visibility) are enumerated in [resolution/README.md · What's locked](resolution/README.md#whats-locked) and [· What's open](resolution/README.md#whats-open).
