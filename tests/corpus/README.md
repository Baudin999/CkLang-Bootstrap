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
"Resolving an effect to a provider"). Runtime *values* — tuning knobs like
`LOG_LEVEL` and secrets — are a separate layer again: a flat `.env.{env}` file,
never `config.{env}.ck` (docs/configuration.md). A multi-file app lives in its
own folder. Module files are PascalCase to match their `mod Name` (modules.md);
`config.*.ck` and `.env.*` files are not modules, so they stay lowercase.

Current apps:

- `greeter/` — the smallest complete app: it *consumes* a stdlib effect (`Log`)
  and tests against its bundled mock, in two files.
  - `Main.ck` — `mod Main`: `greet`, the entry `actor Main`, and the test. It
    declares no effect — `Log` is stdlib, and a second `effect Log` would be a
    project-global name-uniqueness compile error (effect_log.md). The complement
    to `todo/`, which *authors* an effect.
  - `config.dev.ck` — the one-line **resolution** that makes greeter runnable.
    `Log` ships three sinks, so naming the interface is ambiguous until config
    picks one: `Log <- StdoutLog`. The test path skips it (mock resolution is
    implicit); there is no `.env` because `LOG_LEVEL` defaults to `info`.
- `todo/` — a task list over a domain effect (`TaskStore`), in five kinds of
  file that split cleanly by concern:
  - `Todo.ck` — the **contract**: `Task`, `TaskErr`, and the `TaskStore` effect
    plus its mandatory mock. The shared seam; no policy, no entry point.
  - `Main.ck` — the **application**: rendering, the flow (`snapshot`), the entry
    `actor Main`, and the tests. Written against `TaskStore`; names no provider.
  - `TodoSqlite.ck` — a **provider**: the SQLite-backed `provides TaskStore`,
    built on the stdlib `Sql` effect.
  - `config.dev.ck` — the **resolution** for one environment. It binds only the
    effects with a *choice* to make: `Sql <- SqliteEngine` and
    `Log <- StdoutLog`, each of which has multiple providers. `TaskStore` is
    absent — its one implementation (`TodoSqlite`) resolves with no config.
    There is no `config.test.ck`: testing routes through each interface's mock
    implicitly.
  - `.env.dev` — the **runtime values** for that environment. A flat
    `KEY=VALUE` file beside the config, carrying `LOG_LEVEL` (how loud `Log` is)
    and `CK_TRANSPORT`. It tunes the implementations config.dev.ck already chose;
    it never selects one. Shows the resolution-vs-values split concretely
    (docs/configuration.md).

  Shows the same app code running on a deep provider stack in prod
  (`Main` → `TaskStore` → `Sql` → embedded SQLite) and on a single in-memory
  mock in tests — the test path needs no wiring at all, and a different
  environment swaps backends by writing a different `config.{env}.ck`.
- `route/` — a parser for HTTP route patterns (`/api/users/{id: Int}/files/{path:
  String+}`) into the typed `Route` AST of [http-routing.md](../../docs/http-routing.md).
  The first corpus app built from **regular modules**, so the first to show the
  header/impl split (`.ckh` + `.ck`), the mandatory `"""..."""` prose block, and
  `<raises>` docstrings (modules.md). Three modules plus a config:
  - `Route.ckh` / `Route.ck` — the **AST**: `Route`, `Segment` (`Literal` /
    `Placeholder`), `Modifier`, `TypeRef`, all lifted from http-routing.md's
    grammar, plus a pure `show_route` renderer. The `.ckh` declares the public
    types and signatures; the `.ck` holds the bodies. Pure: no effects.
  - `Parser.ckh` / `Parser.ck` — the **parser**: `parse(pattern) -> Route or
    RouteErr`, a recursive descent over `List<Char>`. Malformed patterns are
    *returned* errors (`RouteErr::Malformed` / `GreedyNotLast` / `UnknownType`,
    mirroring http-routing.md's E0701/E0702/E0703), never raised — so no `Panic`,
    no `catch`. It flags the two still-sketched string primitives it leans on
    (`String.chars` / `String::from_chars`) as PROVISIONAL, the same way `todo/`
    flags the pending `Map`/`List` ops.
  - `Main.ck` — the **app**: an entry `actor Main` that parses a few patterns and
    logs each outcome via `Log` (named as an interface; bound below), plus pure
    parser tests that assert whole ASTs by value (`composes Equals`) and match the
    returned errors. The test path touches no effect at all.
  - `config.dev.ck` — the **resolution** `Log <- StdoutLog`. No `.env`
    (`LOG_LEVEL` defaults to `info`); `Route`/`Parser` are pure, so nothing else
    needs binding.

  The complement to the other two: greeter/ *consumes* a stdlib effect and todo/
  *authors* one, while route/ is mostly **pure logic** — its modules declare no
  effects — and it is the only app whose public surface is plain `fn`s and types,
  which is why it is the one that needs header files.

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
