# `effect Sql` — relational database access

**Status: Sketched (added 2026-05-24).** The role, the operation *names*, the
value types, and the capability-budget mechanism are settled here. Exact
operation contracts (full parameter binding, streaming result sets,
transactions) evolve in the standard-library design pass — see
[open questions](../open-questions.md) and the "What is pending design" section below.

This effect closes the long-open sub-question of [open-questions.md #9](../open-questions.md#9-standard-library-scope): **databases are a stdlib
capability, and the capability is named `Sql`, not `Db`.** `Db` implied an
ORM-shaped data-access abstraction; `Sql` is the honest capability — *speak SQL
to a relational engine*. Anything richer (query builders, migrations, an ORM)
is a library built on top of `Sql`, not the stdlib effect.

## Role

`Sql` is the capability for executing SQL statements against a relational
database. A function that reads or writes a database must declare `effect Sql`.
That is the **only** effect such a function declares for its database work —
not `Net`, not `File`, not `Async`. Those live in the *provider*, encapsulated
behind the `Sql` boundary (see [Composition and encapsulation](#composition-and-encapsulation) below). A function with `effect Sql` says "I talk to a
database"; it does not say *how the bytes get there*.

`Sql` is the standard library's first **composed effect** — an effect whose
providers are themselves built out of other effects. Leaf effects (`File`,
`Net`, `Rand`, …) bottom out in the native floor; `Sql` bottoms out in `File`
or `Net`. This is why it is the effect that motivates the `permits`
capability-budget mechanism (see [The capability budget](#the-capability-budget-permits)).

## Operation surface (sketched)

```
effect Sql permits File, Net, Async, Rand, Log {

  /// <summary>Run a row-returning statement (SELECT) and collect the result rows.</summary>
  /// <param name="stmt">The SQL text. `?` placeholders bind positionally to `params`.</param>
  /// <param name="params">Values bound to the statement's placeholders, in order.</param>
  /// <returns>The result rows, in result-set order (possibly empty).</returns>
  /// <raises name="SqlErr::ConnectionFailed">When the database is unreachable.</raises>
  /// <raises name="SqlErr::StatementFailed">When the engine rejects the SQL (syntax, unknown column).</raises>
  /// <raises name="SqlErr::TypeMismatch">When a bound parameter's type does not match the column.</raises>
  fn query(stmt: String, params: List<SqlValue>) -> List<Row> or SqlErr

  /// <summary>Run a non-row-returning statement (INSERT / UPDATE / DELETE / DDL).</summary>
  /// <param name="stmt">The SQL text. `?` placeholders bind positionally to `params`.</param>
  /// <param name="params">Values bound to the statement's placeholders, in order.</param>
  /// <returns>The number of rows the statement affected.</returns>
  /// <raises name="SqlErr::ConnectionFailed">When the database is unreachable.</raises>
  /// <raises name="SqlErr::StatementFailed">When the engine rejects the SQL.</raises>
  /// <raises name="SqlErr::ConstraintViolation">When a unique / foreign-key / check constraint fails.</raises>
  /// <raises name="SqlErr::TypeMismatch">When a bound parameter's type does not match the column.</raises>
  fn execute(stmt: String, params: List<SqlValue>) -> u64 or SqlErr

  test { ... see "The test mock" below ... }
}
```

Two operations cover the whole "send a statement, get a result" loop:
`query` for statements that return rows, `execute` for statements that return
a count. Parameters are **always** bound positionally through `params`, never
interpolated into `stmt` — the `?`-placeholder discipline is what keeps SQL
injection structurally impossible, the same way `Panic::raise`'s mandatory
non-empty hint keeps silent errors impossible.

A statement with no parameters passes the empty list:

```
fn count_todos() -> u64 or SqlErr effect Sql {
  let rows = Sql::query("SELECT COUNT(*) AS n FROM todos", []);
  decode_count(rows[0])
}
```

### `query` vs the `http` slot — same shape, different layer

`Sql::query` returning `List<Row> or SqlErr` is deliberately the same
"send a request, get a typed result-or-error" shape as every other I/O effect.
The difference from `Net` is the abstraction level: `Net` traffics in `Bytes`;
`Sql` traffics in `SqlValue` and `Row`. The serialization between them is the
provider's job.

## Value types

These travel across the `Sql` boundary in both directions. They are plain
`data` / `record` declarations — no language magic.

```
/// The dynamically-typed cell value. SQL is dynamically typed at the wire
/// level; `SqlValue` is the honest representation of "what a column can hold."
data SqlValue {
  Null,
  Int(i64),
  Real(f64),
  Text(String or EmptyString),     // SQL text columns can be empty
  Blob(Bytes),
}

/// One result row: column name -> cell value.
record Row {
  cells: Map<String, SqlValue>,
}
```

`Text(String or EmptyString)` is not an oversight — it is the
`String`/`EmptyString` split (see [type_strings.md](type_strings.md)) meeting
reality. A `VARCHAR` column genuinely can hold the empty string, so the cell
type must admit it. Code decoding a `Text` cell into a non-empty domain field
has to handle the empty case explicitly, which is exactly the visibility the
split exists to force.

Decoding a row matches on the cell type:

```
fn decode_title(row: Row) -> String or SqlErr {
  // Pure decoding — no `effect Sql`, and the failure is RETURNED, not raised
  // (errors.md). `Map` lookup return-shape is pending (see type_collections.md);
  // the contains-then-index form here stays agnostic to whichever shape lands.
  match row.cells.contains("title") {
    false -> SqlErr::StatementFailed("no 'title' column in row; expected the projection to include `title`")
    true  -> match row.cells["title"] {
               SqlValue::Text(t: String)   -> t
               SqlValue::Text(EmptyString) -> SqlErr::TypeMismatch { column: "title",
                                                expected: "non-empty text",
                                                hint: "a todo title column was empty" }
               _                           -> SqlErr::TypeMismatch { column: "title",
                                                expected: "text",
                                                hint: "the `title` column was not text" }
             }
  }
}
```

## `SqlErr`

```
data SqlErr composes Error {
  ConnectionFailed,                               // engine unreachable / open failed
  StatementFailed,                                // engine rejected the SQL
  ConstraintViolation,                            // unique / FK / check failed
  TypeMismatch { column: String, expected: String },
}
```

`ConnectionFailed`, `StatementFailed`, and `ConstraintViolation` are **bare**
([../types.md](../types.md#error-variant-shape-bare-by-default-structured-data-as-payload)):
the engine's own message is not a payload — it goes into the mandatory `hint`
(the constructor's trailing argument), so a separate `String` would only
duplicate it. `TypeMismatch` keeps `column` and `expected` because those are
**caller-actionable** structured data a handler computes with — not prose it
would have to parse back out of the hint — and its explanation still lives in
the `hint:` field. The `SqlErr` value a caller **matches** — or the
meta-substrate sees — therefore carries the typed variant plus its `hint`, with
`TypeMismatch` additionally exposing its two fields. Errors explain themselves;
this is the same bet as everywhere else in the language.

## Composition and encapsulation

This is the design rule the database case exists to pin down. It is stated in
full in [../effects.md](../effects.md#effects-that-compose--encapsulation); the
short version, applied to `Sql`:

1. **Contract operations are rowless.** The `fn query` / `fn execute`
   signatures inside `effect Sql { ... }` declare no `effect` clause. The
   capability *is* the effect.
2. **Providers carry the rows.** A provider's implementing functions declare
   the lower effects they compose — `effect Net, Async, Alloc, Rand, Log` for a
   server client. These are bounded by `permits` (next section).
3. **Callers see only `Sql`.** A function calling `Sql::query` adds `Sql` —
   and only `Sql` — to its own effect row. The provider's `Net`/`File`/`Async`
   do **not** propagate to the caller.

The payoff is concrete: the *same* application code

```
fn list_todos() -> List<Todo> or SqlErr effect Sql { ... }
```

runs unchanged whether `Sql` resolves to an embedded-SQLite provider (which
uses `File`) or a server provider (which uses `Net` + `Async`). If the lower
effects leaked into the caller's row, swapping the backend would change every
database-touching signature in the program. Encapsulation is what makes the
backend a deployment choice instead of a source-code choice — the same
property [the greeter](../../tests/corpus_test_run/greeter/Main.ck) relies on for `Log`.

This is **not** the "umbrella `Io` effect" anti-pattern (see
[../effects.md](../effects.md)). An umbrella effect bundles *unrelated*
capabilities under one name so callers stop declaring what they use. `Sql` is
*one* capability with an implementation — exactly like `File`, whose providers
use syscalls without anyone declaring `effect Syscall`.

## The capability budget: `permits`

`effect Sql permits File, Net, Async, Rand, Log` declares the effect's
**capability budget**: the set of effects a provider of `Sql` is *permitted* to
use in its implementing functions. A provider whose effect rows reach outside
this set is a compile error (`E0511` — see
[../effects.md](../effects.md#the-capability-budget)).

The budget is a security boundary, not an ergonomic one. It extends the
supply-chain rationale that already makes effect names project-globally unique
(see [../effects.md](../effects.md#name-uniqueness)): a third-party `Sql`
provider you pull in **cannot** secretly `Proc::spawn` a subprocess, read
arbitrary files outside its declared `File` use, or open unrelated network
connections — because `Proc` is not in `Sql`'s budget and the compiler refuses
to link the provider. The capability you grant by binding a `Sql` provider is
bounded by what `Sql` itself permits.

Why these five:

| Permitted effect | What a provider uses it for |
|---|---|
| `File` | Embedded engines (SQLite) that read/write a database file. |
| `Net` | Server engines (Postgres, MySQL) reached over a socket. |
| `Async` | Awaiting a server's response without holding the actor's `receive` loop. |
| `Rand` | Client-generated identifiers (statement names, request correlation IDs). |
| `Log` | Slow-query and reconnect logging. |

`Alloc<_>`, `Meta`, and `Panic` are **always permitted** and never listed: the
compiler auto-attaches `Alloc<Ctx>` to any constructing scope, `Meta` is
implicitly bound in every actor, and `Panic` is the universal failure
transport. The `permits` clause lists only the *grantable* capabilities — the
ones a budget could meaningfully deny.

A provider need not use every permitted effect. The budget is a **ceiling, not
a floor**: the embedded SQLite provider below uses only `File` (well within the
budget) and never touches `Net` or `Async`.

## Providers — two shapes

`Sql` has the same provider-form split as every effect (see
[../effects.md](../effects.md#module-providers-vs-actor-providers)), and the
database case shows both forms doing real work.

### Embedded SQLite — a floor provider

SQLite is an in-process engine. The realistic provider wraps the native SQLite
library, the same way `mod PosixFile provides File` wraps syscalls: it is a
**floor provider** built on the native runtime, not on other CkLang effects.

```
// File: src/Providers/SqliteEngine.ck
mod SqliteEngine provides Sql

// Implemented against the native SQLite floor — no CkLang effect row.
// Bounded by the native-floor trust model, not by `permits`.
fn query(stmt: String, params: List<SqlValue>)   -> List<Row> or SqlErr { ... }
fn execute(stmt: String, params: List<SqlValue>) -> u64 or SqlErr      { ... }
```

Because a floor provider has no CkLang effect row, the `permits` budget has
nothing to check on it — floor providers are trusted native code, gated by the
floor, not by the budget. This is also **why embedded SQLite is the right first
backend**: it depends on neither `Net` nor the still-`Pending` `Async`
(see [effect_async.md](effect_async.md)). It works against the effect contract
that exists today.

### Server database — a composed provider

A pure-CkLang client for a server database (e.g. the Postgres wire protocol) is
the **composed provider**, and the one the budget actually constrains. It needs
its own connection state, so it is an `actor … provides Sql`, holding the
socket as an [actor-bounded resource](../types.md#actor-bounded-resources):

```
// File: src/Providers/PgClient.ck
actor PgClient provides Sql {
  const lifetime = Singleton

  state {
    socket: Socket,                       // actor-bounded; closed on despawn
  }

  spawn(host: String, port: u16) -> Unit effect Net, Log, Meta {
    socket = Net::connect(host, port)     // open the connection once
    Log::info("pg: connected to " + host)
  }

  // Every effect in this row is inside `Sql`'s `permits` budget.
  fn query(stmt: String, params: List<SqlValue>) -> List<Row> or SqlErr
      effect Net, Async, Alloc, Rand, Log {
    let id    = Rand::next_u64()                       // statement correlation id
    let bytes = encode_query(id, stmt, params)         // Alloc: serialize the request
    Net::send(socket, bytes)                           // Net: write to the socket
    let reply = await_reply(id)                         // Async: yield until the server responds
    decode_rows(reply)                                  // Alloc: build the Row list
  }

  fn execute(stmt: String, params: List<SqlValue>) -> u64 or SqlErr
      effect Net, Async, Alloc, Rand, Log { ... }

  despawn() -> Unit effect Net { Net::close(socket) }   // resource cleanup on actor death

  test { ... }
}
```

This composed provider is the concrete answer to *"interacting with a database
needs Net, Rand, Log, Panic, Async, Alloc, Meta"* — every one of those shows up
here, in the provider, bounded by `Sql`'s budget, and **invisible to the
application** that just calls `Sql::query`.

## The test mock

Every effect declaration ships a mandatory in-memory `test` block. A mock that
actually *interpreted* SQL would be absurd to write and meaningless to assert
against — so the `Sql` mock is a **stub-and-recorder**: it records every
statement it is handed and returns result rows that a test seeds in advance.
This is how databases are mocked in practice, and it is honest about what the
mock can and cannot verify (it verifies *which SQL ran*, not *what a real engine
would do with it*).

```
test {
  state {
    statements: List<String>           = [],          // every stmt, in order
    stubs:      Map<String, List<Row>> = Map::new(),  // seeded results per stmt
    affected:   u64                    = 0,            // what `execute` reports
  }

  fn query(stmt: String, params: List<SqlValue>) -> List<Row> or SqlErr {
    statements.append(stmt);
    match stubs.contains(stmt) {
      true  -> stubs[stmt]
      false -> []
    }
  }

  fn execute(stmt: String, params: List<SqlValue>) -> u64 or SqlErr {
    statements.append(stmt);
    affected
  }

  seed fn stub(stmt: String, rows: List<Row>) -> Unit { stubs.set(stmt, rows) }
  seed fn set_affected(n: u64)                -> Unit { affected = n }
}
```

A test names `(db: Sql)` to get a fresh stub, seeds the rows a `SELECT` should
return, exercises the code, and asserts on `db.statements` — the SQL that
actually executed, read directly from the mock's state. Note the consequence for *application* testing: because the `Sql`
mock asserts on SQL strings rather than behaviour, the right seam to test an
application against is its **domain effect** (e.g. `TodoStore`), whose mock
holds real in-memory state and asserts on outcomes. `Sql` is the
*infrastructure* seam, tested where the SQL itself is the thing under test — in
the `SqliteTodoStore provides TodoStore` provider, not in the todo app.

## What is locked

- **Existence and name.** `Sql` is a standard effect; the capability is named
  `Sql` (not `Db`). This closes the `Db` sub-question of
  [open-questions.md #9](../open-questions.md#9-standard-library-scope).
- **Composed effect / encapsulation.** Contract operations are rowless;
  providers carry the lower-effect rows; callers see only `effect Sql`.
- **The `permits` capability budget** and its enforcement as a compile error.
- **Parameter binding is positional `?`-placeholder**, never string
  interpolation.
- **The mock is a stub-and-recorder**, not a SQL interpreter.

## What is pending design

- **Transactions.** A scoped `Sql::tx(body)` is the obvious shape, but `body`
  is a function value that itself carries `effect Sql` — which needs
  effect-polymorphic function types (higher-order effects), undesigned in v1.
  Until that lands, multi-statement atomicity has no stdlib surface. (Single
  statements — which the todo corpus uses — need no transaction.)
- **Streaming result sets.** `query` currently collects a `List<Row>`.
  Large result sets want an async-iterator shape, which is blocked on the
  `Async` iterator design ([effect_async.md](effect_async.md), open sub-question 4).
- **Named vs positional parameters.** Only positional `?` is specified; named
  (`:title`) binding is a likely addition.
- **`Row` accessor ergonomics.** Decoding via `match row.cells[...]` is verbose;
  a typed-accessor or row-to-record derivation is a candidate for the design pass.
- **Connection configuration.** Provider *selection* is settled (config's
  `Sql <- PgClient` — see [../effects.md](../effects.md#resolving-an-effect-to-a-provider)),
  and *where* the DSN/credentials live is now settled too: the
  [`.env` values layer](../configuration.md), not `config.{env}.ck`. What
  remains open is the *injection mechanism* — a `Sql` provider's budget excludes
  `Proc`, so it cannot read `DATABASE_URL` itself; the runtime must inject the
  value into the provider's `spawn` args. That wiring is the cross-cutting gap
  tracked in [../configuration.md](../configuration.md#what-is-pending-design).
- **`Async` dependency for server providers.** The composed-provider shape
  above depends on `Async`, still `Pending` ([effect_async.md](effect_async.md)).
  The embedded floor provider does not, which is why it ships first.

## See also

- [../effects.md#effects-that-compose--encapsulation](../effects.md#effects-that-compose--encapsulation) — the composition rule and the `permits` budget, in full.
- [effect_net.md](effect_net.md), [effect_file.md](effect_file.md) — the leaf effects `Sql` providers build on.
- [effect_async.md](effect_async.md) — blocks the server-provider and streaming shapes.
- [type_collections.md](type_collections.md) — `Map`/`List`; `Map` lookup return-shape is pending.
- [type_strings.md](type_strings.md) — why `SqlValue::Text` carries `String or EmptyString`.
- [../types.md#actor-bounded-resources](../types.md#actor-bounded-resources) — the socket-in-the-actor discipline the `PgClient` provider relies on.
