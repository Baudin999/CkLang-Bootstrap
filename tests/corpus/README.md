# Corpus

Real, complete example applications — written in the **full intended CkLang**,
as reference material we can read and talk about.

An app's runnable core is one file. Because `file = module`, a production
**provider** for an effect the app uses is a separate module, and so a separate
file: `todo.ck` is the app (runnable against its effect's in-memory mock);
`TodoSqlite.ck` is the SQLite-backed `provides TaskStore` provider it resolves
to in production. The pair shows the same code running on a mock in tests and on
a real backend in prod, with nothing in the app changing between them.

Current apps:

- `greeter.ck` — the smallest effect/test loop (`Log`).
- `todo.ck` + `TodoSqlite.ck` — a task list over a domain effect (`TaskStore`),
  with a SQLite provider built on the stdlib `Sql` effect. Shows the three-layer
  composition: app → `TaskStore` → `Sql` → `File`.

These are **not** parser fixtures, even though they live under `tests/`:

- No `# expected: tokens` / `# expected: cst` blocks, no golden output.
- Ignored by the `.cktest` conformance harness — it only ingests files
  ending in `.cktest`, and these are plain `.ck` source.
- They may use language the bootstrap parser doesn't cover yet (assignment,
  string `+`, `match` bodies, message sends). The point is to show what a
  real program *looks like*, not what the current slice can parse.

The bar for a corpus file is the opposite of a fixture's: every construct
must be **real and meaningful**. No invented primitives, no placeholder
mocks (`spawn() {}` that does nothing), no dangling helpers. If an operation
isn't in the design docs or stdlib, it doesn't go in.

Each file cites where its constructs come from so claims stay checkable.
