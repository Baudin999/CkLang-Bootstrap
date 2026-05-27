# Diagnostics

The diagnostic registry and its rendering. Every error the compiler emits has a **stable code** (`E####`), a one-line message, and a span; codes are part of the public surface and are golden-tested per [../principles.md#quality-rules-non-negotiable](../principles.md#quality-rules-non-negotiable). This doc owns two things: the **code-block scheme** (below, locked) and — as later slices land — the per-code registry. A minimal **secondary-label** form (a primary span plus zero or more "note" spans, e.g. "first declared here") landed in slice N1 for E0304, which must name both a duplicate declaration and the original. Richer rendering — source-line excerpts, caret underlines, "did you mean" suggestions — remains slice-2+ work, scaffolded here but not yet specified (the `ck_diag` crate keeps the same note).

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
| `E0301` | resolution | **unresolved name reference** (a single-segment value reference resolving to no binder and no module-level declaration); the qualified-path / module-reference half stays reserved for N4 | [N3](resolution/N3-local-scope-resolution.md) |
| `E0302` | resolution | name not in header (private access from outside) | N4 *(reserved)* |
| `E0303` | resolution | wrong-kind reference (type vs. value position) | N4 *(reserved)* |
| `E0304` | resolution | **duplicate top-level declaration** (a name declared twice in one module, regardless of kind — the flat namespace) | [N1](resolution/N1-hir-symbol-table.md) |
| `E0305` | resolution | **duplicate binding in the same scope** (two binders for one name in a single block / parameter list / `match`-arm — a redefinition, not a legal nested shadow) | [N3](resolution/N3-local-scope-resolution.md) |
| `E0401` | header/impl | header declaration without a matching impl | N5 *(reserved)* |
| `E0402` | header/impl | impl-public declaration absent from header | N5 *(reserved)* |
| `E0403` | header/impl | header/impl signature mismatch | N5 *(reserved)* |
| `E0404` | header/impl | a regular module missing its `.ckh` or `.ck` sibling (file-level two-file contract) | [loader L2](module-system/README.md) *(reserved)* |
| `E0501` | effects | effect `Name` declared in two places (project-global uniqueness) | [N2](resolution/N2-effect-uniqueness.md) |
| `E0601` | modules | module dependency cycle (detected at graph build, not during path resolution) | [loader L5](module-system/README.md) *(reserved)* |
| `E0602` | modules | duplicate module qualified name across the dependency closure | [loader L4](module-system/README.md) *(reserved)* |
| `E0603` | modules | filename / directory path does not match the `mod Name` header line | [loader L2](module-system/README.md) *(reserved)* |
| `E0604` | modules | a declared dependency's source is not present on disk | [loader L1](module-system/README.md) *(reserved)* |

*Reserved* rows fix the number and meaning now (the resolution docs already reference them); the row moves to a normal registered entry — with its golden fixture — when the slice lands. `E0304` is the first code this scheme registers: it landed with [N1](resolution/N1-hir-symbol-table.md), carrying a secondary label that names the original declaration, and golden fixtures at `tests/resolve/duplicate_decl.cktest` (the error) and `tests/resolve/symbol_table.cktest` (a clean four-kind module). `E0501` landed with [N2](resolution/N2-effect-uniqueness.md): the project-global effect-uniqueness pass emits it for an effect name declared twice across the build closure, with a "first declared here" label, and golden fixtures at `tests/resolve/duplicate_effect.cktest` (the error) and `tests/resolve/effect_table.cktest` (two distinct effects registering cleanly). Its label is same-file in the golden because cross-file label rendering is still deferred (above); the cross-module collision is covered by a `ck_resolve` unit test until then.

`E0301` and `E0305` landed with [N3](resolution/N3-local-scope-resolution.md), the body-resolution pass. `E0301` fires for a single-segment value reference that resolves to no binder and no module-level declaration (golden `tests/resolve/unknown_reference.cktest`); `E0305` fires for a same-scope duplicate binder, carrying a "first bound here" label (golden `tests/resolve/duplicate_binding.cktest`). Two companion goldens assert what does **not** diagnose: `tests/resolve/body_resolution.cktest` (parameters, `let`s, and a cross-function reference all resolve cleanly) and `tests/resolve/shadowing.cktest` (a nested-scope shadow resolves lexically-closest-wins with no diagnostic — the locked silent-shadow rule). The reference-to-binder resolution itself (which `LocalId` / `ItemRef` each reference resolves to) is asserted by `ck_resolve` unit tests, since the `# expected:` snapshot surface only renders diagnostics, not the resolution map.

## Planned (not yet scaffolded)

- **Rendering** beyond the current form — source-line excerpts and caret underlines. (Secondary "note" label spans landed minimally in N1; a richer multi-label layout is the remaining work.)
- **Suggestion mining** — "did you mean", nearest-name lookup, fix-its.
- **A generated registry check** — a test that every `E####` string in the code base has a row here and a golden fixture, and vice versa. This is the gate that makes the registry a real contract rather than prose; it lands once the analysis-stage codes start accumulating.
