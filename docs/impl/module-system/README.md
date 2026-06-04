# Module system

The loader and linker — the stage that turns a directory on disk into the linked, project-global tables that name resolution queries. It is the front-end stage between the [parser](../03-parser.md) and the [effect-uniqueness pass](../resolution/N2-effect-uniqueness.md) — the step every resolution doc so far has deferred to as "a future module loader." It has two halves:

- the **loader** — *discovery*: find the build's units, walk their files, pair `.ckh` + `.ck`, parse, and assign each module its identity;
- the **linker** — *assembly*: merge those parsed files into two of the project-global tables every later pass reads — the **module table** and the **module dependency graph**. (The third such table, the project-global **effect table**, is built not by the linker but by a distinct front-loaded pass, [N2](../resolution/N2-effect-uniqueness.md), which runs over this same linked module set — see [below](#the-tables-name-resolution-reads).)

"Link against stdlib / packages / modules" is one operation: all three [unit kinds](../../modules.md#the-build-is-a-set-of-units) pour into the same tables. There is no second mechanism for library code — a package is just a project you depend on.

## Where it sits

```
… → Parser → AST → Loader (discover · parse · pair)
                 → Linker (module table · dep graph)
                 → Effect-Uniqueness (N2, project-global · effect table)
                 → Name Resolution (N3+) → …
```

The loader/linker runs once per build, before any per-module resolution. The effect-uniqueness pass ([N2](../resolution/N2-effect-uniqueness.md)) is a **distinct front-loaded pass, not part of the linker**: it runs over the linker's module set and builds the project-global effect table. It landed *ahead* of the loader precisely because it needs only the module *set*, not a dependency *order* ([N2 · Landed](../resolution/N2-effect-uniqueness.md#landed)) — folding it into the linker would misdescribe a pass that is deliberately loader-agnostic. Per-module resolution ([N3](../resolution/N3-local-scope-resolution.md)+) consumes the linker's tables and the effect table together.

## What's locked

From [modules.md](../../modules.md) and the design decisions taken 2026-05-27:

- **The build is a dependency closure of units** — project + stdlib + packages — and all three contribute modules identically. [modules.md · units](../../modules.md#the-build-is-a-set-of-units).
- **A manifest at the project root** names the project and lists dependencies (local paths in v1; acquisition deferred). The root is found by walking upward to the manifest. [modules.md · manifest](../../modules.md#the-manifest-and-the-project-root).
- **Module qualified names are globally unique across the closure** — a duplicate `mod Net::Tcp` is an error (**E0602**), the same flat, supply-chain-driven rule as effect uniqueness; cross-module references carry no package prefix. [modules.md · global uniqueness](../../modules.md#module-names-are-globally-unique).
- **Two files per regular module** (`.ckh` public + `.ck` impl), paired by the loader; self-specifying kinds (effect / actor / trait / provider) are single files. [modules.md · two files](../../modules.md#two-files-per-regular-module-header-and-impl).
- **Filename / directory path must match the `mod Name` header line** (**E0603**). [modules.md · file = module](../../modules.md#file--module-header-line-is-mandatory).

## What's open

- ~~**Manifest filename + schema.**~~ **Decided 2026-05-27 (L1)** — `project.ck`, parsed as CkLang (the `config.{env}.ck` line): v0 reads two top-level constants, `name: String` and `deps: List<String>` (dependency local paths). The reader is shallow (it collects the string literals under those constants; it does not evaluate the file), and forward-compatible — unknown constants are ignored. [modules.md · manifest](../../modules.md#the-manifest-and-the-project-root).
- ~~**Project layout.**~~ **Decided 2026-05-27 (L2)** — a unit's modules live in `<root>/src` when present, else directly under `<root>` (the corpus apps are flat). `project.ck` and `config*.ck` are excluded from module discovery.
- **Nested-module header line** — does `Net/Tcp.ck` declare `mod Tcp` (leaf; the directory supplies the `Net::` prefix) or `mod Net::Tcp`? Read here as **leaf**, consistent with "the name must match the filename"; to confirm. **Still deferred:** L2 discovery is **flat** (non-recursive) — qualified module names (`Net::Tcp`) exist at no layer yet (the parser accepts only `mod <Ident>`), so nested directories are crossed only as separate units via the manifest, never folded into one unit's namespace.
- **Stdlib location on disk** — bundled with the compiler binary vs. a configured path. The loader treats stdlib as an always-present unit regardless; only *where it reads it from* is open. **L6** (below) **landed** the injection *mechanism* — a caller-supplied stdlib root poured into the closure as an implicit unit (`load_project`'s `stdlib: Option<&Path>` param) — which is independent of this question: the open part is what `PathBuf` production resolves to, not how it is loaded. The loader now injects the stdlib when a root is supplied; *where the production driver computes that root from* (bundled vs. configured) is the remaining open piece.
- ~~**Crate placement.**~~ **Decided 2026-05-27** — see [The filesystem abstraction](#the-filesystem-abstraction) below. The **linker** is pure assembly over parsed trees and extends `ck_resolve`; the **loader** lives in a new `ck_load` crate and reads through a `FileSystem` trait, so it never touches `std::fs` directly.
- **Incremental (salsa).** The loader is specced as plain functions; wrapping its steps in the incremental query layer is a later, API-preserving change, taken up only when the editor needs it — not now ([01-front-end.md](../01-front-end.md)). The `FileSystem` trait below is the natural input boundary for that layer when it lands.
- **Package acquisition** — download, registry, version constraints, lockfiles — out of scope; v1 links local paths. [modules.md · v1 ships without](../../modules.md#what-v1-ships-without).

## The filesystem abstraction

Locked 2026-05-27. **Module resolution must not care whether it reads from disk or from memory.** The loader reads every byte through a `FileSystem` trait, never `std::fs` directly:

- **`DiskFs`** — the production implementation, backed by the real filesystem.
- **`MemFs`** — an in-memory implementation (path → source), used by tests.

The [`.cktest`](../../compiler-level-testing.md) harness already cuts a fixture's `# page: <path>` blocks into `(path, source)` entries — its doc comment calls the page table "a virtual file system." A small **page pre-processor** turns those entries into a `MemFs`, so a multi-file module (`Foo.ckh` + `Foo.ck`) is expressed as two pages and the loader exercises the *same* discovery / pairing / merge code it runs on disk. There is no separate "fixture path" through the loader; disk vs. memory is one trait with two implementations.

This is the rust-analyzer `vfs` shape, and it makes the loader's I/O layer thin and its assembly testable without touching a disk — the "compiler is a library first" goal ([01-front-end.md](../01-front-end.md)). The trait and both implementations live in the `ck_load` crate; the linker (assembly) stays in `ck_resolve`. It is also the natural [incremental](#whats-open) input boundary.

**Landed:** the `ck_load` crate with the `FileSystem` trait (`read` + `read_dir`), both implementations — `MemFs` (in-memory, from a fixture's pages) and **`DiskFs`** (the real filesystem) — and the loader (L1/L2) that reads through them. The trait is the only place the loader touches I/O, so the same discovery/pairing code runs against a directory walk or a fixture's pages; a `DiskFs` test loads each `tests/corpus/` app as its own root. **Pending:** the incremental (salsa) query layer that would wrap these steps — taken up only when the editor needs it.

## The tables name resolution reads

The linker builds two of these; the third — the effect table — is built by the front-loaded [N2](../resolution/N2-effect-uniqueness.md) pass over the same module set, not by the linker. Together they are the input to name resolution:

| Table | What it maps | Built by |
|---|---|---|
| **Module table** | qualified name (`Net::Tcp`) → `ModuleId` → merged (header+impl) `ModuleScope` | linker · L4 ✅ (`ProjectModuleTable`) |
| **Module dependency graph** | module → the modules it references; a resolution order; cycles | linker · L5 ✅ (`ModuleGraph`) |
| **Effect table** | `effect Name` → `EffectId` + ops, across the closure | N2 (landed) — *not the linker* |
| trait-impl table | *(later)* `impl T on X` index for coherence + method sugar | post-front-end |

The module table generalizes exactly what `ProjectEffectTable` already does for effects: one project-global structure assembled from many separate files. The two are parallel project-global tables built by different passes — the effect table (N2) is the proof of the model the linker's module table (L4) now follows.

## The slice cascade

Local labels `L1…L6`; global numbers attach at landing ([slices.md](../slices.md)). The planned interleave was **L1–L3 before [N3](../resolution/N3-local-scope-resolution.md)**, **L4–L5 before [N4](../resolution/N4-qualified-paths.md)**. In practice the assembly half landed first, loader-agnostically (the [N2](../resolution/N2-effect-uniqueness.md) pattern): N3 ahead of L1–L3 (over the harness module set), then **L3 + L4** (#33, #34) to give N4 its module table, then **N4** (#35). The **on-disk loader L1 + L2 then landed** (#36, #37) — `ck_load` walks a real directory (or a fixture's `MemFs`) into the parsed, paired `ModuleFile` set L4 already consumed, so disk and memory share one path. The **dependency graph + cycles (L5, E0601) then landed** (#38) — `link_project` mines a cross-module edge from every qualified path head that names *another* module (the [shared head check](#the-slice-cascade)), orders the closure dependency-first, and reports a cycle as **E0601** naming the full path. The **stdlib unit injection (L6) then landed** (#46) — `load_project` grew a `stdlib: Option<&Path>` param; when present it `load_unit`s that root *first*, as an implicit always-present unit pouring its modules into the same closure the project and its deps use, so a project's floor refs (`Memory::*`, `Panic`) cross-module-resolve once injected (no new code; the `ck_cktest` end-to-end fixture proves clean resolution with injection and the **E0301** baseline without it).

| # | Slice | Lands | Gating fixture — the diagnostic that fires | Status |
|---|---|---|---|---|
| L1 | Root & manifest | walk-up root detection (`find_root`); parse `project.ck` (CkLang: `name` + local-path `deps`); enumerate the closure (project + deps, recursively; a visited-set guards a dependency cycle) | a declared dependency whose path has no `project.ck` → **E0604** | #36 ✅ |
| L2 | Discovery & pairing | walk a unit's `src/` (preferred) or root; exclude `project.ck` / `config*.ck`; pair `.ckh`+`.ck` by stem; validate filename ↔ parsed `mod Name` | filename ≠ `mod Name` → **E0603**; a function-declaring `.ckh` with no `.ck` → **E0404** | #37 ✅ |
| L3 | Header/impl scope merge | the deferred [N1](../resolution/N1-hir-symbol-table.md) sub-step: merge a regular module's header (public) + impl (private) into one `ModuleScope` (`collect_file_decls` flips `has_impl` on the merged symbol) | a name declared in `.ckh` and bodied in `.ck` shares one symbol; an impl-only declaration is private | #33 ✅ |
| L4 | Linked module table | assemble every unit's modules into one project-global table (`ProjectModuleTable`); enforce global qualified-name uniqueness | two units declaring `mod Net` → **E0602** naming both; a clean closure tables every module by name | #34 ✅ |
| L5 | Dependency graph & cycles | build edges (path-heads that resolve to modules), a resolution order, cycle detection | a cyclic `A → B → A` → **E0601** naming the full cycle; an acyclic closure yields the order N4 walks | #38 ✅ |
| L6 | Stdlib unit injection | the loader entry point (`load_project`) took a caller-supplied stdlib root (the `stdlib: Option<&Path>` param); when present, `load_unit` loads it *first*, as an implicit unit pouring its modules into the same `Ctx.files`/`visited`/closure the project and its deps use — **not** a manifest `dep` (stdlib is always-present, carries no package prefix, is never declared per-app). No new code; it makes existing cross-module floor refs (`Memory::*`, `Panic`, `OutOfMemory`) resolve and lets the builtin `Assert` effect come *from* `Assert.ck` | a project referencing a stdlib symbol resolves **clean** once injected; the same source without injection is the **E0301** it is today (the `corpus/stdlib` cross-module traps and the `effect Assert` **E0501** collision are the ratchet-down) | #46 ✅ |

A path head (the segment before the first `::`) is a cross-module edge only when it resolves to a module in the table and not to a same-module type — global qualified-name uniqueness (L4) plus the flat top-level namespace (E0304) make that classification unambiguous; the precise head kind-check (`ck_resolve`'s `classify_head`) is **shared verbatim with [N4](../resolution/N4-qualified-paths.md)**, so the graph sees exactly the cross-module references N4 resolves and the two passes can never disagree on what a head names.

Per-slice refinable specs (`L1-*.md` … `L6-*.md`) are split out as each slice is approached, mirroring the resolution cascade; until then this table is the index.

**L6 boundaries (point and stop).** The injection mechanism is path-parameterized and pure — `(fs, project_root, stdlib_root) → LoadedProject`, reading every byte through the same `FileSystem` trait, so it exercises identically against `DiskFs` (the production walk and the `tests/corpus/` apps) and a stdlib-populated `MemFs` (unit fixtures). The corpus reconcile harness passes `tests/corpus/stdlib/`; the production driver passes the bundled location — and that location (bundled-vs-configured) is the one piece L6 leaves [open](#whats-open). Two things L6 deliberately does **not** do: it does not make `tests/corpus/stdlib/` *canonical* (it is a fixture proving the language can express its own floor — the path is a caller input, not a hardcode); and it does not cache the compiled stdlib — artifact caching is an orthogonal layer that wraps the pure stages keyed by content hash, taken up with [incremental](#whats-open), where the always-present-unit boundary makes the invariant-across-the-corpus stdlib the natural first cache target.

**What landed in #46 vs. what it unblocks.** #46 is the loader *mechanism* and its proof: `load_project`'s `stdlib` param, the `ck_load` `MemFs`/`DiskFs` unit tests (the stdlib joins the closure, loads first, collapses against an overlapping dep), and the `ck_cktest` end-to-end fixture (a public floor ref resolves **clean** with injection, is **E0301** without). The corpus `trap.md` *ratchet-down* was the **consumer-side** follow-on, **landed 2026-06-03**: `ck_driver::app::closure_diagnostics` loads each corpus app as a closure through `load_project` (stdlib injected), runs N2 + link + N3 over the merged set, and attributes every diagnostic to its source file by `FileId` (`LoadedProject::path_of`) so the harness reconciles **per file**; the injected stdlib's own files reconcile under the `stdlib` app, not the consumer's. The cross-module `E0301`s (`Memory::*`, `Panic`, `Error::OutOfMemory`) and the header-split refs (`.ckh`-declared types) all ratcheted away; `Arena.ck`, `Log.ck`, `greeter`, `helloWorld`, and `types` reach zero front-end diagnostics. Two N4 narrows fell out of exercising the real stdlib for the first time — effect-op resolution through a same-named capability module (`Log::info`) and constructor-head qualified type paths (`Error::OutOfMemory {}`); see [N4](../resolution/N4-qualified-paths.md#refinements-2026-06-03-closure-reconcile). What did **not** change: the **run** path (`run_actor` / `run_test`) is still single-file, so a corpus app cannot yet be *run* through the injected stdlib (it would block on the stdlib's own unfinished `intrinsic` / `with mut` bodies); unifying the run path waits on the stdlib compiling clean. The residual stdlib traps are now exactly the genuine feature gaps: `intrinsic` (not a resolved body form), `size` in value position, the unparsed `with mut`, and the `effect Assert` E0501 builtin duplicate.

## Diagnostics

New codes in the **modules** (`E06xx`) and **header/impl** (`E04xx`) blocks ([08-diagnostics.md](../08-diagnostics.md)). Registered with golden fixtures as each slice lands:

| Code | Block | Meaning | Slice |
|---|---|---|---|
| `E0404` | header/impl | a function-declaring `.ckh` header with no `.ck` impl (a pure-type header needs none; a lone `.ck` is legal) | L2 ✅ (`ck_load` `MemFs` + `DiskFs` corpus tests) |
| `E0601` | modules | module dependency cycle (detected at graph build, not during path resolution) | L5 ✅ (golden `tests/resolve/module_cycle.cktest`) |
| `E0602` | modules | duplicate module qualified name across the dependency closure | L4 ✅ (golden `tests/resolve/duplicate_module.cktest`) |
| `E0603` | modules | filename does not match the parsed `mod Name` header line | L2 ✅ (`ck_load` tests) |
| `E0604` | modules | a declared dependency's source is not present (no `project.ck` at its local path) | L1 ✅ (`ck_load` tests) |

`E0601` was previously reserved against N4; it moves here because a cycle is a structural property discovered when the graph is built, and N4 then walks an already-acyclic graph — consistent with the [resolution-vs-graph split](../08-diagnostics.md#the-code-block-scheme) the diagnostics scheme already draws.

## How this integrates with resolution and `slices.md`

- The "future module loader" the resolution docs defer to ([resolution/README.md](../resolution/README.md)) is this stage; L3 is the header/impl merge [N1](../resolution/N1-hir-symbol-table.md) parked, and L5 is where E0601 moved from N4.
- N2's loader-agnostic `ModuleSource` set is produced by L1–L2 on disk — and, in fixtures, by the `.cktest` harness's `# page:` table (the same shape, a virtual unit). The linker logic is therefore testable against virtual pages today, with the filesystem walk a thin shell over it.
- When a slice lands: assign its global number in [slices.md](../slices.md), move its row to Done there, and point it at the most specific anchor here or at its split-out `L*-*.md` file.
