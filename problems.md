# Review: `tests/corpus/todo/`

Read all five files and cross-checked every cited construct against the design
docs (`effects.md`, `errors.md`, `effect_sql.md`, `effect_panic.md`,
`type_collections.md`, `type_strings.md`, `modules.md`, `actors.md`).

The four-file split (contract / app / provider / wiring) is clean and the
documentation density is excellent. Most claims check out. There is **one
latent correctness bug**, **one knowingly-broken rule**, and **three
consistency tensions** with the docs / the other corpus app.

## What's correct (verified against docs)

- **Capability budget** — `effect TaskStore permits Sql` (Todo.ck:65) correctly
  bounds `TodoSqlite` to `effect Sql` (+ ambient `Panic`); the decode helpers
  use only `Panic`. Matches effects.md "The capability budget."
- **Rowless contract ops** in `effect TaskStore`; the provider carries the
  `effect Sql, Panic` rows. Matches effects.md §"Effects that compose."
- **`String`/`EmptyString`** — the `add("")` compile-error claim (Todo.ck:36)
  and `decode_text`'s exhaustive `Text(t: String)` / `Text(EmptyString)` match
  (TodoSqlite.ck:140) are correct per type_strings.md:16,57.
- **Error remapping** — `SqlErr` → `TaskErr::Backend` via the 3-arg
  `Panic::raise(..., e)` with cause chaining (TodoSqlite.ck:53) matches
  errors.md. SqlErr is fully subtracted from each op's surface by the
  top-of-function `catch`, so the ops correctly expose only `or Todo::TaskErr`.
- **`?`-placeholders everywhere**, never interpolation — matches effect_sql.md's
  injection discipline.
- **Honestly deferred tests** — the row-decoding happy paths are left out (no
  Map/Row literal yet) rather than written against invented syntax
  (TodoSqlite.ck:184). Respects the README's "no invented primitives" bar.
- ~~**config.test.ck**~~ — since removed (testing is implicit; see Resolved #2).
  The original review noted it correctly omitted `Sql`/`Log`; that file no longer
  exists.

## 🐞 Real bug: the mock's ordering depends on unlocked `Map` behavior

`snapshot_marks_the_completed_task` (Main.ck:95) asserts `lines[0] == "[x] buy
milk"`, `lines[1] == "[ ] write…"`. This relies on the mock's `all()` returning
insertion order:

```
fn all() -> List<Task> or TaskErr { rows.values() }   // Todo.ck:108
```

But `rows` is a `Map<i64, Task>`, and **type_collections.md:33 marks Map
iteration order as *pending*** ("Likely insertion-order…", not locked). The
files are careful to flag the Map *lookup return-shape* as pending
(Todo.ck:113) but silently assume the *iteration order* — a different pending
item.

The SQLite provider is safe because it uses explicit `ORDER BY id`
(TodoSqlite.ck:73). The mock is not: if `Map.values()` lands unordered, the
mock **violates** the contract's documented "insertion order (= id order)"
(Todo.ck:73) and the test becomes flaky.

**Fix:** either sort by id in the mock's `all()`, or add a `Map`-ordering-pending
caveat next to the assertion the way the lookup-shape caveat is already written.

## ✅ Resolved: `test {}` is mandatory for every actor, `Main` included

actors.md now states the rule without exception: every actor carries a `test {}`
block, and the block **may be empty** — `test {}` is the whole ceremony, with
the compiler inferring an empty `spawn` (no hand-written `spawn() {}`). `actor
Main` (Main.ck) and greeter.ck both carry `test {}`; the OPEN QUESTION comments
are gone, and the hollow `test { spawn() {} }` examples in actors.md, syntax.md,
and modules.md were collapsed to `test {}`. What `Main` *verifies* is
app-specific and lives in `test fn`s. The corpus README's "no placeholder mocks"
bar was reconciled to distinguish a faked mock body from the sanctioned empty
block. No remaining open question here.

## 🔧 Doc-reconciliation tensions

1. ✅ **`config { Effect <- Provider }` vs "no `<-`." — RESOLVED (2026-05-26).**
   The full model is now in effects.md · "Resolving an effect to a provider": an
   effect row names a concrete provider *or* the interface; an interface resolves
   to its sole implementation, or — when several exist — to the one a
   `config.{env}.ck` picks via `Effect <- Provider`. `<-` is real (in config),
   reframed as a per-environment **tie-break**, not a mandatory binding. The
   "one canonical provider / no `<-`" language was removed from actors.md,
   effects.md, runtime.md, open-questions.md, and the impl docs
   (lexer/parser/slices/resolution); `<-` returns in the config grammar, just not
   in actor bodies.

2. ✅ **Two mental models for test mocks — RESOLVED (2026-05-26).** One story:
   testing is implicit. A provider inherits the interface's `test {}` mock, so a
   test needs no config — it just names the mock as a parameter to get an
   inspection handle. `config.test.ck` was deleted from the todo corpus; the
   corpus and effects.md/actors.md now tell the same story.

3. ✅ **`p.last` vs `p.seed.last_err()` — RESOLVED (2026-05-26).** One rule now,
   not two models: an effect is a stateless **interface**; its `test {}` is the
   default **mock** (an implementation), and *state belongs to the mock*. A
   `seed fn` **only seeds** that state; **inspection reads the state field
   directly** (`p.last`) — there is no inspection accessor; and **tests assert,
   they never `raise`** unless a raise is the thing under test. The read-back
   seed fns were the antipattern, and it was pervasive, not Panic-only — all were
   reconciled:
   - `last_err()` deleted from effect_panic.md and effects.md; the effects.md
     `divide_by_zero` example now reads `p.last` **and** its failure arm uses
     `assert(false, …)` instead of `Panic::raise(AssertFailed …)`.
   - `seed fn ran()` deleted from effect_sql.md (read `db.statements`).
   - `seed fn all_events()` deleted from meta-substrate.md (read `m.events`);
     `events_of` / `subscriber_count` reclassified from `seed fn` to plain `fn`
     (they read, don't seed).
   - `seed fn current()` deleted from actors.md (read `count` directly).
   - The root prose bug — effects.md's table and actors.md both said `seed fn`
     was for "setup *and inspection*" — was corrected to "setup only," and
     effects.md's mock-inspection bullets now state the rule explicitly.

## ✅ Resolved: cross-corpus config consistency (2026-05-26)

greeter and todo now agree. Neither does per-actor binding. greeter uses the
`Log` interface and ships no config because its scope is the effect + *test*
loop, which resolves to Log's mock implicitly — production sink selection
(`Log <- StdoutLog`, since `Log` has multiple sinks) is the todo corpus's job.
greeter's "no `<-`" comment was rewritten to the interface-resolution model, and
the README no longer claims config is mandatory or implies greeter contradicts
todo.

## Minor / confirm-when-convenient

- **catch-through-closure** (TodoSqlite.ck:74): `all()` does
  `rows.map((r) => decode_task(r))`, where `decode_task` raises `SqlErr` *inside
  a closure invoked by `List.map`*, relying on the top-of-function `catch` to
  intercept it. errors.md describes `catch` as lexically scoped; whether it
  reaches a raise that happens inside a HOF-invoked closure isn't nailed down.
  `add`/`complete`/`remove` call `decode_task` directly in a match arm
  (unambiguously in-scope), so only `all` leans on this — worth a one-line
  confirmation in errors.md.
- **stdlib prelude exemption** (TodoSqlite.ck): `Row`, `SqlValue`, `SqlErr` are
  left unqualified while `Todo::Task`/`Todo::TaskErr` are qualified. This matches
  effect_sql.md's own usage, so it's consistent — but it relies on an unstated
  "stdlib types are ambient" carve-out that modules.md's "fully-qualified
  cross-module references" rule doesn't spell out.
