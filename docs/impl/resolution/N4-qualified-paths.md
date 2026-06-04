# N4 — Module & cross-module paths

| | |
|---|---|
| **Phase** | Body resolution |
| **Status** | ✅ landed (**#35**) — value-position qualified paths; two boundaries deferred (below) |
| **Depends on** | [N3](N3-local-scope-resolution.md), [N1](N1-hir-symbol-table.md), the linked module table ([L3–L4](../module-system/README.md)) |
| **Produces** | qualified-path resolution; kind-checking; privacy |
| **Parser prerequisite** | path expressions + turbofish (slices 10, 24, landed) |
| **Global slice #** | **#35** (after [L3](../module-system/README.md) #33 + [L4](../module-system/README.md) #34, which it anchors against) |

Resolves every fully-qualified cross-module reference (`Net::Tcp::Socket`, `Parser::split::<Int>`) per the [cross-module rules](README.md#cross-module-references). No `use` imports exist, so every cross-module reference reaches here.

## Landed

`ck_resolve::paths` resolves a **value-position** qualified path against the linked [`ProjectModuleTable`](../module-system/README.md) (slice [L4](../module-system/README.md)) and the [`ProjectEffectTable`](N2-effect-uniqueness.md):

- **`PathExpr::segments()`** (ck_syntax) yields each `::`-joined segment, turbofish type-args excluded.
- The body resolver (N3) hands every `is_qualified()` path to `resolve_qualified`, which **anchors the head** to a module (→ narrow into its items) or an effect (→ narrow into its operations), narrows the next segment, then **kind-checks** the final segment against value position (a type or module there → **E0303**) and enforces **privacy** (a private declaration reached cross-module → **E0302**). An unresolved head, or a segment naming nothing in its container, is **E0301**.
- Resolutions are recorded as `Resolution::Item(ItemRef)` (cross-module `fn`/`const`/type) or `Resolution::Op(OpId)` (effect operation), keyed by the path's head span — the same map N3 fills for single-segment references.

### Refinements (2026-06-03, closure reconcile)

Routing the corpus harness through the project closure ([module-system](../module-system/README.md)) exercised N4 against the real stdlib for the first time and exposed two narrows it had not needed before:

- **Effect operation through a same-named capability module.** The stdlib wraps each capability effect in a like-named module — `mod Log` ⊃ `effect Log`, `mod Panic` ⊃ `effect Panic`. So `classify_head` anchors `Log` to the **module**, and `narrow_in_module` looks up `info` as a module item — which it is not. The narrow now **falls back to the same-named effect's operations** when a segment names no module item, so `Log::info` / `Panic::raise` resolve to the op. Module items still take precedence; the fallback only fires when the module has no such item.
- **Constructor-head qualified type paths.** A record literal whose head is a qualified type path (`Error::OutOfMemory {}`) is *value-position* code, but its head legitimately names a **type** — which `value_or_wrong_kind` rejects (E0303, correct for `let x = Mod::T`). `resolve_constructor_path` gives constructor heads their own narrow that accepts the type; the body resolver (`resolve_record`) routes record-literal heads through it. This is **not** the deferred type-annotation axis — a record literal is a value expression.

This makes the cross-module **type/variant qualification rule** concrete: a type or variant declared in another module is named `Module::Type` / `Module::Type::Variant` (e.g. `Error::OutOfMemory`, `Log::LogLevel::Info`), never bare — type names are module-scoped (only *module* names are flat-global, E0602). Cross-module `Mod::Type::Variant` variant access remains deferred (recorded by no one) alongside same-module variants.

Codes register in [08-diagnostics.md](../08-diagnostics.md#registry) with goldens `tests/resolve/{qualified_path,wrong_kind_path,private_path,unresolved_module}.cktest` (and `duplicate_module.cktest` for the linker's E0602); resolved handles are asserted by `ck_resolve` unit tests, since the snapshot surface renders only diagnostics.

### Two deferred boundaries (point and stop)

- **Data variants.** A head that is a *same-module type* (`Color::Red`), or a `Mod::Type::Variant`, is a variant access. [N1](N1-hir-symbol-table.md) records only the `data` type's name, not its variants, so N4 records nothing and leaves it for the variant-collection slice — exactly as N3 deferred *every* qualified path to N4.
- **Type-position paths.** `Net::Tcp::Socket` in a type annotation is a cross-module reference too, but the resolver does not yet walk type positions (no annotation — single- or multi-segment — is resolved today). N4 owns value-position paths; the type-position axis arrives with the type-annotation walk.

## Goal

Split a `::` path, anchor its first segment to a visible top-level module, narrow each subsequent segment (nested module → item → `data` variant → effect operation), kind-check the final segment against its grammar position, and enforce structural privacy.

## Gating fixture

A wrong-kind reference (type-like in value position or vice versa) → **E0303**; a private impl-only declaration reached from outside → **E0302**; a valid qualified path resolves to the right handle. (Module cycles are caught upstream by the [linker](../module-system/README.md), **E0601**; N4 walks the acyclic graph.)

## Scope

- **In:** `::` segment narrowing; kind-checking (type vs value position); structural privacy (E0302); unresolved-module (E0301).
- **Out:** module-cycle detection (E0601 — moved upstream to the [linker](../module-system/README.md)); header/impl matching (N5); method-call sugar (deferred wall).

## Bounded by

One open item still bounds the *reach* of resolution (not whether it runs): **cross-module visibility of `data` / `record`** beyond direct dependents (graph-proximity vs. flat public namespace, [README · open questions](README.md#open-questions)). What landed resolves header-vs-impl (structural) privacy — public if in the `.ckh`, private otherwise — and **points and stops** where the open graph-proximity rule would *widen* a public declaration's reach. It does not pick that rule.

## Open questions / to refine

- The `data`/`record` cross-module visibility rule (above).
- **Variant collection** — unblocks the deferred `Color::Red` / `Mod::Type::Variant` resolution (records the `data` type's variants, which [N1](N1-hir-symbol-table.md) does not yet).
- **Type-position qualified paths** — co-arrive when the resolver starts walking type annotations.
- **Effect-op overload selection** — N4 resolves an overloaded `Effect::op` to the *first* matching operation; choosing among overloads by signature is type-stage work.
- The **E0302 secondary label** — pointing at the cross-module declaration — lands with cross-file diagnostic rendering ([08-diagnostics.md](../08-diagnostics.md)).
