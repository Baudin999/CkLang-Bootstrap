# Corpus

Real, complete example applications — written in the **full intended CkLang**,
as reference material we can read and talk about.

Because `file = module`, the parts of an app are separate files: the contract
it agrees on, the application that uses it, and each provider that implements
it. An app names either an effect *interface* or a concrete provider; an
interface with a single implementation resolves to it automatically, and only
when several implementations exist does a `config.{env}.ck` file pick one per
environment (`Effect <- Provider`). Nothing is hidden — resolution is the sole
implementation, an explicit config choice, or a compile error (docs/effects.md ·
"Resolving an effect to a provider"). A multi-file app lives in its own folder.
Module files are PascalCase to match their `mod Name` (modules.md);
`config.*.ck` files are not modules, so they stay lowercase.

Current apps:

- `greeter.ck` — the smallest effect/test loop (`Log`); a single-file app.
- `todo/` — a task list over a domain effect (`TaskStore`), in four kinds of
  file that split cleanly by concern:
  - `Todo.ck` — the **contract**: `Task`, `TaskErr`, and the `TaskStore` effect
    plus its mandatory mock. The shared seam; no policy, no entry point.
  - `Main.ck` — the **application**: rendering, the flow (`snapshot`), the entry
    `actor Main`, and the tests. Written against `TaskStore`; names no provider.
  - `TodoSqlite.ck` — a **provider**: the SQLite-backed `provides TaskStore`,
    built on the stdlib `Sql` effect.
  - `config.dev.ck` — the **wiring** for one environment. It binds only the
    effects with a *choice* to make: `Sql <- SqliteEngine` and
    `Log <- StdoutLog`, each of which has two providers. `TaskStore` is absent —
    its one implementation (`TodoSqlite`) resolves with no config. There is no
    `config.test.ck`: testing routes through each interface's mock implicitly.

  Shows the same app code running on a deep provider stack in prod
  (`Main` → `TaskStore` → `Sql` → embedded SQLite) and on a single in-memory
  mock in tests — the test path needs no wiring at all, and a different
  environment swaps backends by writing a different `config.{env}.ck`.

These are **not** parser fixtures, even though they live under `tests/`:

- No `# expected: tokens` / `# expected: cst` blocks, no golden output.
- Ignored by the `.cktest` conformance harness — it only ingests files
  ending in `.cktest`, and these are plain `.ck` source.
- They may use language the bootstrap parser doesn't cover yet (assignment,
  string `+`, `match` bodies, message sends). The point is to show what a
  real program *looks like*, not what the current slice can parse.

The bar for a corpus file is the opposite of a fixture's: every construct
must be **real and meaningful**. No invented primitives, no faked mock
bodies (an operation that pretends to do work), no dangling helpers. If an
operation isn't in the design docs or stdlib, it doesn't go in. (An empty
`test {}` on a leaf actor is sanctioned, not a placeholder: every actor must
carry the block, and the compiler infers an empty `spawn` — see
[actors.md](../../docs/actors.md) · "test".)

Each file cites where its constructs come from so claims stay checkable.
