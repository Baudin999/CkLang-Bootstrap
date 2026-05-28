# Diagnostics

The diagnostic registry and its rendering. Every error the compiler emits has a **stable code** (`E####`), a one-line message, and a span; codes are part of the public surface and are golden-tested per [../principles.md#quality-rules-non-negotiable](../principles.md#quality-rules-non-negotiable). This doc owns two things: the **code-block scheme** (below, locked) and — as later slices land — the per-code registry. A minimal **secondary-label** form (a primary span plus zero or more "note" spans, e.g. "first declared here") landed in slice N1 for E0304, which must name both a duplicate declaration and the original. Richer rendering — source-line excerpts, caret underlines, "did you mean" suggestions — remains slice-2+ work, scaffolded here but not yet specified (the `ck_diag` crate keeps the same note).

## Collection vs. reporting (locked 2026-05-28)

The compiler splits **error collection** from **error reporting**:

- **Collection** — each pass emits one diagnostic event per occurrence, at the finest granularity available: one event per missing record field, one per missing projection slot, one per unsatisfied constraint, one per duplicate slot. **Never batch at the collection layer.**
- **Reporting** — a separate display layer consumes the collected events and decides how to present them: merges related events, batches per literal, enriches with docs snippets, calibrates verbosity per consumer (AI agent, human at a terminal, the editor). Reporting may be slower than collection; the cost of a rich, AI-readable message is amortized against the cost of an AI re-trying without it.

This is the [errors-at-the-core](../errors.md) principle made operational: collection captures everything; reporting shapes it. The architecture `ck_diag` enforces today is one reporter; the split is what lets more reporters (editor, AI-consumer) be added without touching any pass. Every per-slice spec in this directory models its diagnostics as **per-occurrence events**, even when the user-visible default merges them.

## The code-block scheme

Locked 2026-05-26. Each compiler stage owns a contiguous block of the `E####` space, so a code's leading digits identify the stage that raised it — `E03xx` is always name resolution, `E07xx` is always the type system. This is the long-run-legible choice over a single dense sequence: the AI and the human both read the stage off the code without a lookup.

| Range | Stage / concern | Owning crate(s) |
|---|---|---|
| `E0000`–`E0299` | **Syntax** — lexing + parsing (token errors, parse/recovery errors) | `ck_lex`, `ck_parser` |
| `E0300`–`E0399` | **Name resolution** — scopes, reference resolution, kind-checking, duplicate declarations | `ck_resolve` |
| `E0400`–`E0499` | **Header/impl matching & visibility** — the two-file `.ckh`/`.ck` contract | `ck_resolve` |
| `E0500`–`E0599` | **Effects** — project-global uniqueness, effect-row checking, provider/DI binding | `ck_resolve`, `ck_effects` |
| `E0600`–`E0699` | **Modules** — graph structure: cycles, path validity, closure assembly | `ck_resolve` |
| `E0700`–`E0799` | **Type system** — inference, constraints, narrowing, returned-error (`or`-surface) checking, panic-payload propagation | `ck_types` |
| `E0800`–`E0899` | **Runtime / eval-time** (reserved) | `ck_eval` |
| `E0900`+ | reserved | |

Two distinctions the table encodes deliberately:

- **Reference-resolution failures vs. module-graph structure.** "Unresolved module reference" is a resolution failure (`E03xx`); "module cycle" is a structural property of the module graph (`E06xx`). They land in different blocks because they are different concerns caught by different passes.
- **Effect *uniqueness* is an effects concern, not a resolution one** — it lives in `E05xx` even though the front-loaded pass that detects it runs inside `ck_resolve`. The code follows the concern, not the crate.

### Grandfathering — why adopting blocks costs zero renumbering

Codes assigned before this scheme was locked (`E0001`–`E0115`, all lexer + parser) happen to fall entirely below `E0300`, so every one of them already sits in the syntax block. **No existing code is renumbered**; no golden fixture changes. The scheme is adopted purely by reserving `E0300`+ for the analysis stages going forward.

### Lexer and parser share the syntax block

Lex and parse are one syntactic front-end and their codes were assigned intermixed from the start (`E0001`–`E0115` is not split by stage). They share `E0000`–`E0299` rather than getting separate blocks. Splitting them would require renumbering live codes and their goldens for a purely cosmetic gain, so it is **not** done. If a future need justifies the churn, it is a deliberate renumber operation, recorded here.

### Assignment within a block

Numbers within a block are assigned **by concern at registration time, not by landing order** — the first resolution code to ship need not be `E0301`. The registry below is the authority; a slice that lands a new code adds its row here in the same change, with at least one golden fixture under `tests/diag/`.

## Registry

The authoritative per-code list for the **syntax** block (`E0001`–`E0115`) lives with its golden fixtures and the `ck_diag` call sites; it is not re-transcribed here. Analysis-stage codes are registered here as they land:

| Code | Stage | Meaning | Lands in |
|---|---|---|---|
| `E0301` | resolution | **unresolved name reference** — a single-segment value reference resolving to no binder and no declaration ([N3](resolution/N3-local-scope-resolution.md)), *or* a qualified path whose head names no visible module/effect, or a segment that names nothing in the module/effect it narrows ([N4](resolution/N4-qualified-paths.md)) | [N3](resolution/N3-local-scope-resolution.md) / [N4](resolution/N4-qualified-paths.md) |
| `E0302` | resolution | **name not in header** — a private (impl-only) declaration reached by a qualified path from another module; the message names the remedy (declare it in the owning module's header to make it public) | [N4](resolution/N4-qualified-paths.md) |
| `E0303` | resolution | **wrong-kind reference** — a type-like final segment used in value position (`let p = Mod::SomeType`) | [N4](resolution/N4-qualified-paths.md) |
| `E0304` | resolution | **duplicate top-level declaration** (a name declared twice in one module, regardless of kind — the flat namespace) | [N1](resolution/N1-hir-symbol-table.md) |
| `E0305` | resolution | **duplicate binding in the same scope** (two binders for one name in a single block / parameter list / `match`-arm — a redefinition, not a legal nested shadow) | [N3](resolution/N3-local-scope-resolution.md) |
| `E0306` | resolution | *Reserved* — **duplicate single-kind actor slot** (a second `spawn` or `despawn` in one actor; `receive<T>` and `http` may repeat per the [actor slot model](../actors.md#the-actor-slot-model)). Carries a "first declared here" label, same shape as E0304 / E0305 / E0501 | [N8](resolution/N8-actor-decl.md) *(spec, not yet landed)* |
| `E0307` | resolution | *Reserved* — **actor-slot inside an effect's `test { … }` block** (a `spawn` / `receive` / `despawn` member where only `state` / `fn` / `seed fn` are legal). The parser superset-accepts these tokens in any test block; N7 enforces the effect-vs-actor distinction at the resolver. Primary at the offending keyword, secondary at the enclosing `effect` declaration | [N7](resolution/N7-test-decl.md) *(spec, not yet landed)* |
| `E0401` | header/impl | **header `fn` signature with no matching body in the impl** (only functions pair across the two files; a `record`/`data`/`const` lives wholly in one file) | [N5](resolution/N5-header-impl-matching.md) |
| `E0402` | header/impl | **retired** — no trigger under purely-structural visibility: an impl-only declaration is simply private, never an error in itself. The consumer-side "referenced a private declaration" error is `E0302` | [N5](resolution/N5-header-impl-matching.md#why-there-is-no-e0402) *(retired)* |
| `E0403` | header/impl | **header/impl `fn` signature mismatch** (structural-shape diff: arity, parameter types/names, return type, generics, effect clause — not resolved types) | [N5](resolution/N5-header-impl-matching.md) |
| `E0404` | header/impl | **a `.ckh` header that declares functions but has no `.ck` impl** to body them (a header of pure type definitions needs no impl; a lone `.ck` is legal, with no public surface — the narrow file-level half of the two-file contract; per-declaration matching is N5) | [loader L2](module-system/README.md) |
| `E0501` | effects | effect `Name` declared in two places (project-global uniqueness) | [N2](resolution/N2-effect-uniqueness.md) |
| `E0601` | modules | module dependency cycle (detected at graph build, not during path resolution) | [linker L5](module-system/README.md) |
| `E0602` | modules | **duplicate module qualified name** across the dependency closure (a second `.ck`/`.ckh` declaring one `mod Name`) | [loader L4](module-system/README.md) |
| `E0603` | modules | **filename does not match the `mod Name` header line** (read from the parsed header, not line 1 — files may lead with a comment) | [loader L2](module-system/README.md) |
| `E0604` | modules | **a declared dependency's source is not present** (no `project.ck` at the manifest's local-path entry) | [loader L1](module-system/README.md) |

*Reserved* rows fix the number and meaning now (the resolution docs already reference them); the row moves to a normal registered entry — with its golden fixture — when the slice lands. A **retired** row records a number that was reserved but will never ship, because its planned trigger turned out not to exist — the number is kept (not reused) so the decision stays legible; `E0402` is the first (its producer-side "impl-public without header" check has no trigger under purely-structural visibility — see [N5](resolution/N5-header-impl-matching.md#why-there-is-no-e0402)). With N1–N5 and the loader/linker landed, the analysis-stage reserved rows are **E0306** (for the upcoming [N8 actor-decl slice](resolution/N8-actor-decl.md)) and **E0307** (for the upcoming [N7 test-decl slice](resolution/N7-test-decl.md), the actor-slot-inside-effect-test-block rejection). Other potential N7 diagnostics fall under E0304 / E0305 (no new codes for duplicate test fns or duplicate test-block members). `E0304` is the first code this scheme registers: it landed with [N1](resolution/N1-hir-symbol-table.md), carrying a secondary label that names the original declaration, and golden fixtures at `tests/resolve/duplicate_decl.cktest` (the error) and `tests/resolve/symbol_table.cktest` (a clean four-kind module). `E0501` landed with [N2](resolution/N2-effect-uniqueness.md): the project-global effect-uniqueness pass emits it for an effect name declared twice across the build closure, with a "first declared here" label, and golden fixtures at `tests/resolve/duplicate_effect.cktest` (the error) and `tests/resolve/effect_table.cktest` (two distinct effects registering cleanly). Its label is same-file in the golden because cross-file label rendering is still deferred (above); the cross-module collision is covered by a `ck_resolve` unit test until then.

`E0404`, `E0603`, and `E0604` landed with the [on-disk loader](module-system/README.md) (slices L1–L2, `ck_load`). They are emitted while *discovering and pairing* files, before resolution: `E0603` when a file's name disagrees with its parsed `mod Name`; `E0404` when a `.ckh` declaring functions has no `.ck` sibling; `E0604` when a manifest dependency's local path has no `project.ck`. The loader surfaces only these **structural** diagnostics — lex/parse errors stay the parser's surface (a `.ckh`'s bodyless `fn` signatures are expected there, since the parser has no header mode yet). They are covered by `ck_load`'s `MemFs` unit tests and a `DiskFs` test that loads each `tests/corpus/` app as its own root; golden `.cktest` coverage waits on a loader-aware harness mode.

`E0301` and `E0305` landed with [N3](resolution/N3-local-scope-resolution.md), the body-resolution pass. `E0301` fires for a single-segment value reference that resolves to no binder and no module-level declaration (golden `tests/resolve/unknown_reference.cktest`); `E0305` fires for a same-scope duplicate binder, carrying a "first bound here" label (golden `tests/resolve/duplicate_binding.cktest`). Two companion goldens assert what does **not** diagnose: `tests/resolve/body_resolution.cktest` (parameters, `let`s, and a cross-function reference all resolve cleanly) and `tests/resolve/shadowing.cktest` (a nested-scope shadow resolves lexically-closest-wins with no diagnostic — the locked silent-shadow rule). The reference-to-binder resolution itself (which `LocalId` / `ItemRef` each reference resolves to) is asserted by `ck_resolve` unit tests, since the `# expected:` snapshot surface only renders diagnostics, not the resolution map.

`E0601` landed with [L5](module-system/README.md), the dependency-graph half of the linker. After building the module table (L4), `link_project` mines a cross-module edge from every qualified path head that names *another* module — classified by the same `classify_head` check N4 resolves with — then a depth-first walk reports a back-edge to a module still on the recursion stack as a cycle, naming the full path (`A → B → A`) and pointing at the reference that closes it. The golden is `tests/resolve/module_cycle.cktest` (two mutually-referencing modules); the dependency-first resolution order and the no-self-edge / variant-access exclusions are asserted by `ck_resolve` unit tests. A cycle is a *structural* property of the graph, so it is caught here at graph build, not during path resolution — N4 walks the already-acyclic graph (`docs/impl/resolution/N4-qualified-paths.md`).

`E0302`, `E0303`, and the N4 half of `E0301` landed with [N4](resolution/N4-qualified-paths.md) (qualified-path resolution), atop the linker (`E0602`, slices [L3–L4](module-system/README.md)). `E0301` (qualified) fires when a path head names no visible module/effect (golden `tests/resolve/unresolved_module.cktest`); `E0303` when a type-like final segment sits in value position (golden `tests/resolve/wrong_kind_path.cktest`); `E0302` when a private declaration is reached cross-module (golden `tests/resolve/private_path.cktest`); `E0602` when two units declare one `mod Name` (golden `tests/resolve/duplicate_module.cktest`). `tests/resolve/qualified_path.cktest` is the companion clean golden: a cross-module public `fn` and an effect operation both resolve with no diagnostic. The handle each path resolves to (cross-module `FnId`, `OpId`) is asserted by `ck_resolve` unit tests, as for N3. **`E0302` carries no secondary "declared here" label in v0** — its declaration sits in another file, and that label waits for the same cross-file diagnostic rendering E0501's does; the self-contained primary message names the owning module *and the remedy* instead (``private to module `M` — to call it, declare it in `M`'s header to make it public``). (`E0602`'s label is safe because both `mod Name` spans coincide byte-for-byte across the two files.)

`E0401` and `E0403` landed with [N5](resolution/N5-header-impl-matching.md), the header/impl cross-check, run inside the linker once a module's `.ckh` and `.ck` are merged. Only `fn`s pair across the two files (a `record`/`data`/`const` lives wholly in one), so the check collects each file's top-level functions and matches by name: a header `fn` with no impl body is **E0401** (primary on the header declaration; golden `tests/resolve/header_without_impl.cktest`); a header `fn` whose impl signature diverges is **E0403** (primary on the impl declaration, message carrying both `FnDecl::signature_shape` diffs; golden `tests/resolve/signature_mismatch.cktest`). `tests/resolve/header_impl_match.cktest` is the clean companion. A header with *no* impl file at all is the file-level E0404 (loader), so N5 stays silent there rather than firing E0401 per signature. **E0402 was retired** (above): the producer-side "impl declaration should be public" check it reserved a code for has no trigger under purely-structural visibility, and the consumer-side privacy error is E0302.

## Planned (not yet scaffolded)

- **Rendering** beyond the current form — source-line excerpts and caret underlines. (Secondary "note" label spans landed minimally in N1; a richer multi-label layout is the remaining work.)
- **Suggestion mining** — "did you mean", nearest-name lookup, fix-its.
- **A generated registry check** — a test that every `E####` string in the code base has a row here and a golden fixture, and vice versa. This is the gate that makes the registry a real contract rather than prose; it lands once the analysis-stage codes start accumulating.
