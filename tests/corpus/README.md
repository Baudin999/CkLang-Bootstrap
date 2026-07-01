# Corpus

Real, complete example applications — written in the **full intended CkLang**,
as reference material we can read and talk about.

The corpus is **positive examples only**: every app is valid, runnable
CkLang that demonstrates how a real implementation is written. It is *not* a
place to test unhappy paths. A deliberately-broken program (an undeclared name,
a malformed body, a resolution error) is not a "real-world example" — it is a
unit test, and its home is a `.cktest` fixture under `tests/resolve/`,
`tests/parser/`, `tests/types/`, … where the diagnostic it must fire is asserted
exactly. The corpus's own gaps are different: they are the *unfinished
compiler's* failures on otherwise-valid code, declared per app in `trap.md` and
ratcheted away (below) — never authored-invalid source.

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

- `helloWorld/` — the canonical first program: print one fixed line. Printing
  is never a free statement (the only way to emit text is the `Log` capability),
  so even this declares an effect — `greeter/` stripped to its core, without the
  parameter or the test.
  - `Main.ck` — `mod Main`: an entry `actor Main` whose `spawn` prints
    `"hello, world"` via `Log::info`, naming the `Log` interface (bound below).
    Empty `test {}` — no state to mock.
  - `config.dev.ck` — the one-line **resolution** `Log <- StdoutLog`, the same
    tie-break greeter needs because `Log` ships three sinks. No `.env`
    (`LOG_LEVEL` defaults to `info`). The test path needs neither file.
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
- `counter/` — the smallest program where two actors *talk to each other*. The
  other three apps each have a single `actor Main` whose only slot is `spawn`;
  counter/ is the one that shows the rest of the actor model. One file plus a
  config:
  - `Main.ck` — `mod Main`: a `data CounterMsg { Inc, Report }`, a `Counter`
    actor with mutable `state` and a `receive<CounterMsg>` mailbox that replies
    through `sender` and `stop()`s, and an entry `Main` that spawns the counter,
    drives it with `target.send(msg)`, and receives the reply in its own
    `receive<i64>` (actors.md · "Multi-typed receive"). Two tests: one drives
    the actor's `test {}` mock and reads its `state` back (the same direct-field
    inspection greeter/ and todo/ use), and one asserts the *message exchange
    itself* over the meta substrate (`meta: MetaStream`, matching `MessageSent`
    / `MessageReceived` / `ActorDespawned`) — the inter-actor flow no other
    corpus app can assert, and the surface that lands with the floor (R8) and the
    runtime-test slice (T5), the same floor route/ waits on.
  - `config.dev.ck` — `Log <- StdoutLog`, so `Main` can log the final total. No
    `.env`: `LOG_LEVEL` and `CK_TRANSPORT` defaults (`info`, `mailbox`) suffice.

  The messaging counterpart to greeter/'s effect loop: greeter/ shows the
  effect/test loop with one actor, counter/ shows two actors and a typed mailbox.
- `calc/` — a tiny arithmetic evaluator, built to show **both failure lanes of
  errors.md side by side**. route/ shows accountable failures that are
  *returned*; calc/ shows that lane *and* the raise-to-return boundary. A second
  regular module (so a `.ckh`/`.ck` pair) plus an app and a config:
  - `Calc.ckh` / `Calc.ck` — the **module**: a self-recursive `Expr` AST
    (`Lit` / `Add` / `Mul` / `Div`), a `CalcErr` (`DivByZero` / `Overflow`), and
    a pure `evaluate`. Division by zero is an accountable outcome, so it is a
    RETURNED `CalcErr::DivByZero` propagated with explicit `match` arms (no
    `?`-operator; errors.md). Integer overflow is the runtime's catastrophic
    `IntegerOverflow` *raise* (type_primitives.md · "Integer overflow traps");
    `evaluate` TRAPS it with a boundary `catch` and converts it to a returned
    `CalcErr::Overflow` — "the boundary pattern that turns a raise into the
    accounted-for return lane" (errors.md · "catch"). Pure: no effects.
  - `Main.ck` — the **app**: an entry `actor Main` that evaluates a couple of
    expressions and logs each outcome via `Log`, plus pure tests that match the
    returned union for the happy path, the returned `DivByZero`, and the
    trapped-and-returned `Overflow`. The test path touches no effect.
  - `config.dev.ck` — `Log <- StdoutLog`; the `Calc` module is pure, so nothing
    else needs binding. No `.env`.

  The complement to route/ on the failure axis: route/ returns its errors and
  raises nothing, calc/ adds the *raise* lane and the discipline of trapping it
  at the boundary (errors.md · "Great design: drive raises to zero").
- `fibonacci/` — the corpus's **numeric recursion**, built to show the two
  canonical recursion shapes side by side and to be the poster child for the
  recursion-bound family (recursion_bounds; docs/impl/runtime/R3). route/ and
  calc/ recurse over a *data shape* (a `List<Char>`, an `Expr` AST); fibonacci
  recurses over a *number*. A third regular module (a `.ckh`/`.ck` pair) plus an
  app and a config:
  - `Fib.ckh` / `Fib.ck` — the **module**: two total, pure functions over `u64`.
    `fib` is the naive definition — it calls *itself twice*, the exponential tree
    recursion (a self-cycle in the call graph) every recursion-bounds discussion
    opens with; `fib_linear` seeds and delegates to a private tail-recursive
    `fib_acc` that walks the sequence once (linear call depth). Both are the
    purest functions in the corpus — **total**: no effect row and no `or` error
    surface, the first module here whose `fn`s carry nothing but their arguments
    and result. The base-case guard (`n <= 1`, `remaining == 0`) is what keeps
    the unsigned `u64` decrements from underflowing. Being cycles, `fib` and
    `fib_acc` would each carry a recursion-depth annotation — omitted while its
    *spelling* is open (open-questions.md; R3 · "the recursion-bound spelling is
    the only blocker"), exactly as route/ and calc/ omit theirs. When the
    spelling lands, this is the app that gains it first.
  - `Main.ck` — the **app**: an entry `actor Main` that logs one number from each
    definition via `Log`, plus pure tests that pin the base cases and `fib(10) =
    55`, and one that iterates a turbofish-bounded list literal (`[…]::<u64, 6>`)
    with `for-in` to assert the two definitions agree. The test path touches no
    effect.
  - `config.dev.ck` — `Log <- StdoutLog`; the `Fib` module is pure, so nothing
    else needs binding. No `.env`.

  The complement to route/ and calc/ on the recursion axis: they recurse to
  *parse* and to *evaluate*, fibonacci recurses to *count* — and it is the app
  that will carry the recursion-bound annotation once its spelling is decided
  (recursion_bounds).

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

## `trap.md` — declaring the gap to the unfinished compiler

Because a corpus app is the *full intended language* and the bootstrap compiler
is not finished, running an app through today's front-end provokes diagnostics —
a different set per app, and per file within an app. We do **not** hide that in
the test harness; we declare it, next to the app, in an optional `trap.md`. It
is a **trap file, not a README**: its machine-read part is, **per module file**,
a `### <File>` heading followed by a ```` ```trap ```` fenced block of
`E####: line, col` lines — the exact `# trap` grammar `.cktest` fixtures use
(1-based, column in Unicode scalars). An empty block under a heading declares
"checked, currently clean"; any non-`trap` fenced block and all prose are
ignored. (`trap.md` is for the **corpus only** — fixtures use `# trap` directly.)

```markdown
### Main.ck

​```trap
E0301: 37, 5
​```
```

The single corpus harness (`crates/ck_driver/tests/corpus.rs`) reconciles each
module file's declared block against the diagnostics that file actually
produces, **strict-exhaustive and full both ways** (`reconcile_diagnostic_traps`,
the same engine `.cktest` uses):

- a declared trap that **stops firing** (the compiler grew — e.g. stdlib `Log`
  resolution lands) is reported `unfired` and fails the build — the cue to
  ratchet `trap.md` *down*;
- a diagnostic with **no declared trap** (a regression, or new intended-language
  surface the slice now reaches) is reported `untrapped` and fails the build.

So `trap.md` is a ratchet, not a waiver: as the compiler matures each app's file
shrinks, and when it empties the app compiles clean and its runtime test
ratchets up to assert behavior. An app with no `trap.md` is asserted to compile
with zero diagnostics. (`helloWorld/trap.md` is the worked example: one `E0301`
for the not-yet-resolvable stdlib `Log` effect.)

**Every** app is trap-gated — there is no manifest and no "parked" state. The
gate sweeps this directory directly, so a new folder is reconciled the moment it
lands, and "uncovered" is never silent. A multi-file app is reconciled like any
other: today's single-file loader can't see sibling modules, so its cross-module
references resolve to nothing (`E0301`) — that is a real compiler gap, declared
in the app's `trap.md` and ratcheted away when closure resolution lands, never
an excuse to exempt the app. The same harness has an **inspect mode** for humans
(`./scripts/test.sh --corpus[:NAME[:FILE]]`): a role-aware, full-pipeline print
of every file's diagnostics, replacing the retired parser-only smoke. Run it to
see exactly what a file emits before writing its `trap.md`.
