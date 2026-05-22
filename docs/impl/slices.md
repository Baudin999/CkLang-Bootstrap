# Implementation slices

The CkLang compiler is built one **slice** at a time: a small, end-to-end vertical unit of work that lands a coherent piece of the pipeline (a new token shape, a new production, a new diagnostic family) together with its tests and its doc updates. A slice is the unit at which the codebase moves from "doesn't have X" to "has X with gates", in a single PR.

Numbering is global across stages, not per-stage. Slices run in the order they were landed; the lexer and parser interleave at the beginning, then later slices stay inside the production they extend.

This file is the index. Each row links to the **impl doc** that describes the slice's mechanics and to the **design doc(s)** the slice realizes. The cascade rule (parser slices 10+) is locked in [03-parser.md](03-parser.md#expression-parsing): `expressions → blocks → statements → patterns → match → catch / defer / return / assert → for`. Out-of-cascade work (declarations, lambdas, literals, blocked items) lands as its own slices in parallel.

## Status legend

| Symbol | Meaning |
|---|---|
| ✅ | Landed in `master` |
| ⏳ | In progress on a working branch |
| ⬜ | Not yet started; design is locked |
| 🚫 | Blocked on an open design item |

## Done

| # | Title | Status | Impl doc | Design doc(s) |
|---|---|---|---|---|
| 1 | Lexer foundation — spans, diagnostics, `.cktest` harness | ✅ | [02-lexer.md](02-lexer.md) | [../syntax.md](../syntax.md) |
| 2 | Lexer — comments, keywords, literals, error codes | ✅ | [02-lexer.md](02-lexer.md) · [Diagnostic codes](02-lexer.md#diagnostic-codes) | [../syntax.md](../syntax.md) |
| 3 | Parser bootstrap — custom CST + `ModuleHeader` | ✅ | [03-parser.md](03-parser.md#cst-shape) | [../modules.md](../modules.md) |
| 4 | Lexer extensions — hex/bin/oct ints, underscore separators, real-program fixtures | ✅ | [02-lexer.md · Number literals](02-lexer.md#number-literals) | [../syntax.md](../syntax.md) |
| 5 | Top-level item loop + `RecordDecl` + minimal `TypeExpr` | ✅ | [03-parser.md · Declaration parsing](03-parser.md#declaration-parsing) | [../records.md](../records.md) · [../syntax.md](../syntax.md) |
| 6 | `DataDecl` + bare / positional / named-field variants | ✅ | [03-parser.md · Declaration parsing](03-parser.md#declaration-parsing) | [../types.md](../types.md) |
| 7 | `FnDecl` signature + brace-balanced placeholder `Block` body | ✅ | [03-parser.md · Declaration parsing](03-parser.md#declaration-parsing) | [../syntax.md#function-declaration-rules](../syntax.md#function-declaration-rules) · [../effects.md](../effects.md) |
| 8 | `TraitDecl` + `TraitMethod` (no privileged `Self`) | ✅ | [03-parser.md · Declaration parsing](03-parser.md#declaration-parsing) | [../traits.md](../traits.md) |
| 9 | `ImplDecl` — unified `<TypeArgs>` form | ✅ | [03-parser.md · Declaration parsing](03-parser.md#declaration-parsing) | [../traits.md](../traits.md) |
| 10 | Pratt expression core — literals, paths, calls, members, unary, binary | ✅ | [03-parser.md · Slice 10](03-parser.md#slice-10-locked-surface) | [../syntax.md](../syntax.md) |
| 11 | Blocks — wired expressions into `Block`, added `Block` as primary | ✅ | [03-parser.md · Slice 11](03-parser.md#slice-11-blocks) | [../syntax.md](../syntax.md) |
| 12 | Statements — `LetStmt`, `ExprStmt`, `;` terminator | ✅ | [03-parser.md · Slice 12](03-parser.md#slice-12-statements) | [../syntax.md#statements](../syntax.md#statements) |
| 13 | Patterns — literal / ident / wildcard / list / record / sum-variant / type-asserting | ✅ | [03-parser.md · Slice 13](03-parser.md#slice-13-patterns) | [../syntax.md#list-patterns](../syntax.md#list-patterns) · [../records.md](../records.md) |

## Pending — parser cascade

These three slices complete the dependency cascade locked 2026-05-21 in [03-parser.md · Expression parsing](03-parser.md#expression-parsing). They land in order; each unblocks the next.

| # | Title | Status | Impl doc | Design doc(s) |
|---|---|---|---|---|
| 14 | `MatchExpr` + `MatchArm` + `when` guard | ⬜ | [03-parser.md · Pattern parsing](03-parser.md#pattern-parsing) | [../syntax.md#pattern-guards-with-when](../syntax.md#pattern-guards-with-when) · [../syntax.md](../syntax.md) (match arms in worked examples) |
| 15 | `catch` / `defer` / `return` / `assert` statements | ⬜ | [03-parser.md · Statements and blocks](03-parser.md#statements-and-blocks) | [../errors.md](../errors.md) · [../assert.md](../assert.md) · [../principles.md](../principles.md) |
| 16 | `for` loop | ⬜ | (TBD section in 03-parser.md) | (TBD; not yet covered in `../syntax.md`) |

The `when` guard listed for slice 13 in the earlier draft moved to slice 14 (locked 2026-05-22): the production has no caller until match arms exist, so wiring it in slice 13 would land dead code. The relocation does not reorder the cascade — `when` stays adjacent to `MatchArm`, which is where every grammar uses it.

## Pending — out of cascade

Work that doesn't gate the cascade but is still on the parser's road. Each can land between cascade slices without disturbing them.

| Title | Status | Impl doc | Design doc(s) |
|---|---|---|---|
| Lambda expressions (`=>` bodies) | ⬜ | [03-parser.md · Expression parsing](03-parser.md#expression-parsing) | [../syntax.md#lambda-syntax](../syntax.md#lambda-syntax) |
| List literals (`[a, b, c]`) | ⬜ | [03-parser.md · Expression parsing](03-parser.md#expression-parsing) | [../syntax.md#list-patterns](../syntax.md#list-patterns) (construction mirrors patterns) |
| Record literals (`R { x, y }`) | ⬜ | [03-parser.md · Expression parsing](03-parser.md#expression-parsing) | [../records.md](../records.md) |
| Indexing (`expr[i]`) | ⬜ | [03-parser.md · Expression parsing](03-parser.md#expression-parsing) | [../syntax.md](../syntax.md) |
| Turbofish in value position (`::<T>`) | ⬜ | [03-parser.md · Path expressions vs turbofish](03-parser.md#path-expressions-vs-turbofish) | [../syntax.md#disambiguating--from-comparison](../syntax.md#disambiguating--from-comparison) |
| `if` / `while` as expressions, range expressions | ⬜ | [03-parser.md · Expression parsing](03-parser.md#expression-parsing) | [../syntax.md](../syntax.md) |
| Boolean-keyword algebra (`and` / `or` / `not` / `is` / `is not`) | 🚫 | [03-parser.md · Boolean-keyword algebra](03-parser.md#boolean-keyword-algebra-parens-required) | blocked on a precedence enumeration in [../syntax.md](../syntax.md); currently emits E0047 |
| `EffectDecl` — full effect declarations | ⬜ | [03-parser.md · Declaration parsing](03-parser.md#declaration-parsing) | [../effects.md](../effects.md) |
| `ConstDecl` — module-level constants | ⬜ | [03-parser.md · Declaration parsing](03-parser.md#declaration-parsing) | [../modules.md](../modules.md) |
| `TestDecl` — `test fn` declarations | ⬜ | [03-parser.md · Declaration parsing](03-parser.md#declaration-parsing) | [../effects.md](../effects.md) (test-block contract) |
| `mod X provides Effect` declarations | ⬜ | [03-parser.md · Declaration parsing](03-parser.md#declaration-parsing) | [../effects.md](../effects.md) |
| `ActorDecl` | 🚫 | [03-parser.md · What's blocked](03-parser.md#whats-blocked) | blocked on todo #1 (actor-vs-task keyword shape); design in [../actors.md](../actors.md) |
| HTTP route literals (if language-level) | 🚫 | [03-parser.md · What's blocked](03-parser.md#whats-blocked) | blocked on todo #8; design in [../http-routing.md](../http-routing.md) |

## After the parser

Once the parser cascade closes, the next slices move down the pipeline into the docs listed in [README.md · Planned documents](README.md#planned-documents). The numbering continues from wherever the parser left off; each downstream stage opens its own cascade.

| Stage | Impl doc | Status |
|---|---|---|
| Name resolution | [04-name-resolution.md](04-name-resolution.md) | scaffolded, ready to start once parser-cascade slices land |
| Type system | (`05-type-system.md`, not yet scaffolded) | blocked on linear types (todo #6) |
| Effect graph | (`06-effect-graph.md`, not yet scaffolded) | blocked on `Async` (todo #3) and standard effect contracts (todo #7) |
| Interpreter | (`07-interpreter.md`, not yet scaffolded) | blocked on actor kinds (todo #1), `Async` (todo #3) |

## How to update this file

When a slice lands, edit this index in the same PR that lands the implementation:

1. Move its row from a pending table to **Done**, with status ✅.
2. If the slice introduces new impl-doc sections, update the **Impl doc** link to point at the most specific anchor (`03-parser.md#slice-N-...`).
3. If a pending slice's design moves to "locked", flip 🚫 → ⬜ and remove the "blocked on" note.

The cascade order itself is locked; do not reorder slices 13–16 without a design-level discussion first.
