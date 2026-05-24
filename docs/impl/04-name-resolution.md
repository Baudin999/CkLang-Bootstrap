# Name Resolution

Maps every identifier in source to a stable, fully-qualified declaration handle. Runs after parsing (with an AST in hand) and produces a name-resolved HIR for the type checker.

Detailed type inference, constraint solving, and effect-row checking are out of scope here — see the planned `05-type-system.md` and `06-effect-graph.md` (tracked under [Planned documents](README.md#planned-documents)).

## Two-pass shape

1. **The effect-uniqueness pass** — front-loaded, project-global, runs before per-module resolution.
2. **Per-module resolution** — for each module's header and impl, resolve every identifier reference to a declaration.

The output is a HIR where every reference carries a typed handle (`ModuleId`, `TypeId`, `EffectId` + `OpId`, `FnId`, `ConstId`, `FieldId`, `LocalId`). Subsequent passes work in terms of handles, not strings. Original source spans are retained on every reference.

## What's locked

The rules below come from already-locked language design. The resolver implements them; it does not re-decide them.

- **Module path = directory structure + `mod Name` header.** Filename must match. [../modules.md](../modules.md).
- **Two-file model per regular module** (`Name.ckh` for the public API + `Name.ck` for bodies + privates).
- **Visibility is purely structural**: declarations in the header are public; impl-only declarations are private. No `pub` keyword anywhere.
- **Header declarations may only reference other header declarations or stdlib/primitive types.**
- **Effects, actors, traits, and provider modules are self-specifying** — no separate header file; their full surface is part of the impl.
- **No `use` imports.** Every cross-module reference is fully qualified.
- **Project-global effect-name uniqueness.** Duplicate `effect Name` declarations across the dependency closure are E0501 ([../effects.md](../effects.md), project-cklang memory).
- **PascalCase for type-level declarations** (`data`, `record`, `trait`, `effect`, `actor`, `mod`, provider modules). Effect operation names are lowercase. Value-level identifier casing is open.
- **The four-symbol grammar removes context-dependent disambiguation.** `Foo::bar` is a type/module path; `foo.bar` is a value member access. The resolver knows which kind of thing it is reaching from the syntax alone ([../syntax.md#the-orthogonal-four-symbol-rule](../syntax.md#the-orthogonal-four-symbol-rule)).

## What's open

These gate parts of the resolver:

- **Capability resolution algorithm** (project-cklang memory: "open"). Gates the `uses { Foo <- Provider }` resolution path; v0 design lives in the planned `06-effect-graph.md` (see [Planned documents](README.md#planned-documents)) once unblocked.
- **`const` evaluation rules** ([open-questions.md item #25](../open-questions.md#25-const-evaluation-rules)). Gates compile-time evaluation of constants used in type positions. (The previous `comptime` framing — open-questions item #1 — was dropped 2026-05-22; this is its surviving piece.)
- **Stdlib scope contents.** Depends on what the stdlib actually contains; gated on todo #7 (standard effect contracts).
- **Cross-module visibility of `data` and `record`** beyond direct dependents (Rust-style graph-proximity privacy vs. flat public namespace). Open.

Mechanics below describe what the resolver does *around* these. Where a specific algorithm depends on one of them, the doc points and stops.

## The effect-uniqueness pass

Runs once per build, before any per-module resolution. Covers the local project plus all transitive dependencies' effect declarations.

### Algorithm

1. Walk every module's AST in the dependency closure (project + libs).
2. Collect every `effect Name { ... }` declaration into a `HashMap<EffectName, SourceLoc>`.
3. On insertion collision, emit **E0501** ("effect `Name` declared in two places") naming both source locations. Both registrations are kept marked-conflicting so downstream stages do not cascade further errors on the same name.
4. The pass output is a `ProjectEffectTable` mapping `EffectName -> EffectId`, with each `EffectId` pointing at its operation surface (op names + parsed signatures).

### Why front-loaded

Per [../effects.md](../effects.md) and project-cklang memory: supply-chain security. A malicious dependency shipping `effect Log` must be detected before any code references `Log::info` — the operations look identical at call sites, only the conflict is the signal. Running this pass first means the error surfaces before any cascade of "unknown symbol" diagnostics that would bury it.

## Per-module resolution

Each module is resolved independently after the effect-uniqueness pass. Module order is by dependency topology — a module's header is resolved before any dependent module's references to it are checked.

### Scope stack

For an identifier reference inside a module, lookup walks inner-to-outer:

| # | Scope | Contains |
|---|---|---|
| 1 | **Block** | Local bindings: `let`, pattern bindings, `match`-arm bindings, lambda parameters, function parameters, `for` bindings. |
| 2 | **Item** | The enclosing declaration's binders: trait type parameters (ordinary generics — see [../traits.md](../traits.md)), actor `state` fields, actor `const`s, `impl` `self`. |
| 3 | **Module** | Declarations in this module's header (public) and impl (private). Includes the implicit self-reference `mod ThisModule`. |
| 4 | **Project effects** | The `ProjectEffectTable` built by the effect-uniqueness pass. |
| 5 | **Stdlib** | Names from the standard library. Always visible without import. |
| 6 | **Primitives** | `Int`, `String`, `EmptyString`, `Bool`, `Nothing`, `List`, `Map`, etc. Always visible. |

Shadowing of stdlib or primitives is a compile error. Shadowing inside nested block scopes follows the design decision once locked (currently open in the user feedback loop).

### Cross-module references

Every cross-module reference is fully qualified: `Net::Tcp::Socket`, `Parser::split::<Int>`, `OrderTelemetry::checkout_completed`. Resolution:

1. Split the path at `::`.
2. The first segment must be a top-level module name visible in the project. If not, **E0301 unresolved module** (code TBD).
3. Each subsequent segment narrows the current resolved node: nested module → item in module → variant of `data` → operation of effect.
4. The final segment's *kind* must be compatible with the surrounding grammar position. Type position expects a type-like; value position expects a value-like. Mismatch is **E0303 wrong-kind reference** (code TBD).
5. Resolving to a private (impl-only) declaration from outside its declaring module is **E0302 name not in header** (code TBD).

Error code numbers above are tentative; the diagnostic registry in [08-diagnostics.md] is the source of truth once registered.

### Header/impl matching

After `Name.ckh` and `Name.ck` have each resolved independently, the resolver cross-checks:

- Every header declaration must have a corresponding impl declaration with a matching signature → **E0401 header without impl** if missing.
- Every impl declaration that *should* be public (per casing/role rules) must appear in the header → **E0402 impl-public without header** if missing.
- Header and impl signatures must agree → **E0403 header/impl signature mismatch** with a precise diff.

(Codes TBD.)

### Forward references

Forward references **within a module** are unrestricted: a function may reference a record declared later in the same file. The resolver builds a complete symbol table for the module's header and impl before resolving any reference body.

Forward references **across modules** are restricted to the dependency DAG. Cycles between modules are **E0601 module cycle** (code TBD) naming the full cycle.

### Method-call sugar

`p.show()` desugars to `Show::show(p)` when uniquely resolvable ([../traits.md](../traits.md) via project-cklang memory). The resolver attempts the sugar:

1. Look up the type of `p` (requires partial type info; method-call sugar resolution interleaves with type inference — see the planned `05-type-system.md`).
2. Find all traits `T` such that `impl T on TypeOf(p)` is in scope and `T` declares an `fn show`.
3. If exactly one match: rewrite to `T::show(p)`.
4. If zero: **E050X method not found**.
5. If multiple: **E050Y ambiguous method** naming all candidates.

## HIR after resolution

The resolved HIR replaces every identifier reference in the AST with a typed handle. Each handle is:

| Handle | What it points to |
|---|---|
| `ModuleId` | A module declared somewhere in the project. |
| `TypeId` | A `record`, `data`, or `data` variant. |
| `TraitId` | A trait declaration. |
| `EffectId` + `OpId` | An effect and one of its operations. |
| `FnId` | A function declared in a module, actor, trait, or `impl`. |
| `ConstId` | A `const` declaration. |
| `FieldId` | A record or actor `state` field. |
| `LocalId` | A block-scoped binding (let, parameter, pattern binding). |

Every handle resolves through a stable interner; equal handles compare equal in O(1). Source spans are retained on every reference for diagnostics.

## Open questions

- Shadowing rules at scope boundaries (same-scope shadowing: error or allow). Small design conversation.
- Capability resolution algorithm — blocked on dedicated design conversation.
- Stdlib scope contents — gated on todo #7.
- Cross-module visibility of `data` / `record` (graph-proximity vs flat) — open.
- Whether a single module may declare multiple actors with overlapping `http` paths (compile-time route-collision check). Probably yes-detect / no-allow once route templating lands (todo #8).
