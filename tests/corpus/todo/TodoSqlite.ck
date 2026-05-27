// TodoSqlite — the production provider for the `TaskStore` capability, backed
// by an embedded SQLite database.
//
// It implements the `TaskStore` contract declared in `Todo.ck`. The application
// (`Main.ck`) depends only on that effect; this module is the layer that turns
// each `TaskStore` operation into SQL and back — see docs/stdlib/effect_sql.md ·
// "Composition and encapsulation". It uses the domain types by their qualified
// names (`Todo::Task`, `Todo::TaskErr`), since there are no imports (modules.md).
//
// Two declarations, two jobs:
//
//   - `mod TodoSqlite provides TaskStore` (the header below) declares
//     *conformance*: TodoSqlite implements every operation of the `TaskStore`
//     contract, in the right shapes. The compiler checks this on its own,
//     independent of any environment.
//   - Resolution is then automatic: TodoSqlite is the *only* implementation of
//     `TaskStore` in the build, so the interface the app names resolves to it
//     with no config entry and no tie to break (docs/effects.md · "Resolving an
//     effect to a provider"). The application's flow never names TodoSqlite.
//
// It is a `mod ... provides` (stateless): the connection and the SQLite engine
// live inside the `Sql` provider beneath it (docs/effects.md · "Module
// providers vs actor providers"); this layer is pure translation. `Sql`, unlike
// `TaskStore`, has two implementations (`SqliteEngine`, `PgClient`), so the
// lower layer IS chosen by config — `config.dev.ck` selects `Sql <- SqliteEngine`.
// Schema and migrations are a separate concern — this provider assumes a `todos`
// table:
//
//     CREATE TABLE todos (id INTEGER PRIMARY KEY, title TEXT NOT NULL, done INTEGER NOT NULL)
//
// Canonical source path would be `Providers/TodoSqlite.ck` (modules.md:
// filename matches module name); kept flat in `todo/` here to sit beside the app.

mod TodoSqlite provides TaskStore

// --- Operations -----------------------------------------------------------
//
// Each op declares `effect Sql` — and *nothing else*. In particular it carries
// NO `effect Panic`: nothing here raises. `Sql`'s accountable failures are
// RETURNED, not raised — `Sql::query` yields `List<Row> or SqlErr` and
// `Sql::execute` yields `i64 or SqlErr` (docs/stdlib/effect_sql.md) — so this
// layer handles failure by *matching* the result and *returning* the domain
// error. This is the "great design" rule from docs/errors.md made concrete: an
// accountable failure (the DB is down, a row is malformed) is an error you
// model and match, never a panic. A `TaskStore` op with `effect Panic` would be
// a smell — an untrapped raise that should have been a returned error.
//
// Parameters bind positionally through `?` placeholders — never interpolated
// into the SQL — so injection is structurally impossible (effect_sql.md).
//
// Each op maps a low-level `SqlErr` into the domain's `TaskErr::Backend` by
// matching the `Sql` result's error arm and returning the converted error. The
// runtime sets the converted error's `cause` to the matched `SqlErr`
// automatically (errors.md · "Converting one error into another"), so the original
// `SqlErr` — carrying its own `hint` — is preserved in `cause`; this layer supplies
// only its own `hint` saying what it was doing. `Backend` is a BARE variant
// (docs/types.md · "bare by default"): there is no payload to duplicate the hint,
// because the upstream error lives in `cause`. `complete` and `remove` additionally
// return `TaskErr::NotFound` from an empty result / zero rows affected — a domain
// outcome, not a storage failure. The mandatory non-empty `hint` is the trailing
// (here, only) argument of every error constructor (errors.md):
// `TaskErr::Backend(hint)`, `TaskErr::NotFound(id, hint)`.

fn add(title: String) -> Todo::Task or Todo::TaskErr effect Sql {
  let rows = match Sql::query(
    "INSERT INTO todos (title, done) VALUES (?, 0) RETURNING id, title, done",
    [SqlValue::Text(title)]
  ) {
    rs: List<Row> -> rs
    e:  SqlErr    -> return Todo::TaskErr::Backend("could not add task")
  };
  match rows {
    [r, ..] -> match decode_task(r) {
                 t: Todo::Task -> t
                 e: SqlErr     -> return Todo::TaskErr::Backend("could not decode inserted row")
               }
    []      -> Todo::TaskErr::Backend("insert did not return the stored row (INSERT ... RETURNING produced no row)")
  }
}

fn all() -> List<Todo::Task> or Todo::TaskErr effect Sql {
  let rows = match Sql::query("SELECT id, title, done FROM todos ORDER BY id", []) {
    rs: List<Row> -> rs
    e:  SqlErr    -> return Todo::TaskErr::Backend("could not list tasks")
  };
  // Decode row-by-row, returning the first decode failure as a domain error.
  // With no implicit propagation (errors.md), mapping a fallible decoder over a
  // list needs either an explicit accumulator (shown) or a stdlib `try`-map
  // combinator; the exact list-building API is pending (type_collections.md),
  // so the accumulator/`+`-append shape here is PROVISIONAL — what is locked is
  // the return+match shape, not the collection ops.
  let mut acc: List<Todo::Task> = [];
  for r in rows {
    acc = match decode_task(r) {
      t: Todo::Task -> acc + [t]
      e: SqlErr     -> return Todo::TaskErr::Backend("could not decode a task row")
    };
  }
  acc
}

fn complete(id: i64) -> Todo::Task or Todo::TaskErr effect Sql {
  let rows = match Sql::query(
    "UPDATE todos SET done = 1 WHERE id = ? RETURNING id, title, done",
    [SqlValue::Int(id)]
  ) {
    rs: List<Row> -> rs
    e:  SqlErr    -> return Todo::TaskErr::Backend("could not complete task")
  };
  match rows {
    [r, ..] -> match decode_task(r) {
                 t: Todo::Task -> t
                 e: SqlErr     -> return Todo::TaskErr::Backend("could not decode updated row")
               }
    []      -> Todo::TaskErr::NotFound(id, "no task has id " + Show::show(id))
  }
}

fn remove(id: i64) -> Unit or Todo::TaskErr effect Sql {
  match Sql::execute("DELETE FROM todos WHERE id = ?", [SqlValue::Int(id)]) {
    0         -> Todo::TaskErr::NotFound(id, "no task has id " + Show::show(id))
    n: i64    -> ()
    e: SqlErr -> return Todo::TaskErr::Backend("could not remove task")
  }
}

// --- Row decoding (private helpers) ---------------------------------------
//
// Not in any public surface, so no docstrings required (modules.md). These are
// pure — they carry NO effect row — and they *return* `or SqlErr` on a
// malformed row rather than raising it. They turn the dynamically-typed cells of
// a `Row` (effect_sql.md) into the statically-typed fields of a `Task`. A
// returned `SqlErr` still carries a full `hint`/`site`/`stacktrace`/`cause`
// (errors.md · "An error is just data"); the hint is the trailing constructor
// argument, or the `hint:` field on a named-field variant.

fn decode_task(row: Row) -> Todo::Task or SqlErr {
  let id    = match decode_int(row, "id")     { n: i64 -> n,    e: SqlErr -> return e };
  let title = match decode_text(row, "title") { t: String -> t, e: SqlErr -> return e };
  let done  = match decode_done(row, "done")  { b: Bool -> b,   e: SqlErr -> return e };
  Todo::Task { id: id, title: title, done: done }
}

fn cell(row: Row, col: String) -> SqlValue or SqlErr {
  match row.cells.contains(col) {
    true  -> row.cells[col]
    false -> SqlErr::StatementFailed("result row has no column '" + col + "'; expected the projection to include " + col)
  }
}

// `cell` returns `SqlValue or SqlErr`; each decoder matches that union once —
// the `e: SqlErr` arm propagates a missing-column error, the typed arms decode,
// and the `_` arm builds a fresh `TypeMismatch` (its `hint:` is the named hint
// field — errors.md).
fn decode_int(row: Row, col: String) -> i64 or SqlErr {
  match cell(row, col) {
    SqlValue::Int(n) -> n
    e: SqlErr        -> e
    _                -> SqlErr::TypeMismatch { column: col, expected: "integer",
                          hint: "column " + col + " was not an integer" }
  }
}

// A `TEXT` cell is `SqlValue::Text(String or EmptyString)` — the String/
// EmptyString split (type_strings.md) forces the empty case to be handled
// rather than silently flowing into a non-empty `Task.title`.
fn decode_text(row: Row, col: String) -> String or SqlErr {
  match cell(row, col) {
    SqlValue::Text(t: String)   -> t
    SqlValue::Text(EmptyString) -> SqlErr::TypeMismatch { column: col, expected: "non-empty text",
                                     hint: "column " + col + " was empty" }
    e: SqlErr                   -> e
    _                           -> SqlErr::TypeMismatch { column: col, expected: "text",
                                     hint: "column " + col + " was not text" }
  }
}

// SQLite has no boolean type; `done` is stored as the integer 0 or 1.
fn decode_done(row: Row, col: String) -> Bool or SqlErr {
  match cell(row, col) {
    SqlValue::Int(0) -> false
    SqlValue::Int(_) -> true
    e: SqlErr        -> e
    _                -> SqlErr::TypeMismatch { column: col, expected: "integer flag (0 or 1)",
                          hint: "column " + col + " was not an integer flag" }
  }
}

// --- Tests: the provider against the `Sql` stub-recorder -------------------
//
// effect_sql.md ("The test mock") is explicit that the SQLite provider — not
// the app — is where the `Sql` mock earns its keep. The mock is a
// *stub-and-recorder*: it records every statement handed to it and returns rows
// (or an affected count) a test seeds. So the thing under test here is the
// *infrastructure* contract: WHICH statement each operation emits
// (parameterized, never interpolated), and HOW each maps an empty result /
// affected-count into the domain.
//
// Because failures are now RETURNED, not raised, a test inspects an outcome by
// MATCHING the op's return value — there is no `Panic` recorder and no `p.last`.
// Each test still receives the `Sql` mock as a parameter (`sql: Sql`) — the
// parameter IS the recorder's state (its `statements` list, its `affected`
// count). Setup uses `seed fn`s (`sql.set_affected(n)` seeds the count
// `execute` will report); a `seed fn` only ever seeds. The provider's own ops
// are same-module, so they are called unqualified (`add`, `all`, ...); their
// internal `Sql::query` / `Sql::execute` route to `sql`.
//
// DEFERRED — the row-DECODING happy paths. Asserting that `add` / `all` /
// `complete` return a populated `Task` means the mock must return seeded `Row`s,
// i.e. a test must build a `Map<String, SqlValue>` — and there is no Map/Row
// literal yet (collections construction is pending; effect_sql.md · "What is
// pending design": Row accessor ergonomics). The honest way to cover decoding is
// the "seed the database" path: bind `Sql` to a real embedded SQLite, seed it
// with a `seed fn` running real INSERTs, then assert on the decoded `Task`s.
// That needs the test-selects-a-real-provider wiring, still to be designed, so
// those tests are left for that pass rather than written against invented syntax.

// `add` emits exactly one parameterized INSERT ... RETURNING. With no row
// seeded, RETURNING is empty — the provider's own guard returns a domain
// `Backend`, not a crash and not a raise.
test fn add_emits_parameterized_insert_and_returns_backend_on_empty_returning(sql: Sql) {
  match add("buy milk") {
    t: Todo::Task              -> Assert::check(false, "empty RETURNING should yield Backend")
    Todo::TaskErr::Backend     -> ()
    Todo::TaskErr::NotFound(_) -> Assert::check(false, "expected Backend, not NotFound")
  }
  Assert::equal(
    sql.statements,
    ["INSERT INTO todos (title, done) VALUES (?, 0) RETURNING id, title, done"],
    "add emits exactly one parameterized INSERT ... RETURNING"
  );
}

// `all` emits the ordered SELECT. With no rows seeded the result is empty, which
// decodes to an empty list and returns no error.
test fn all_emits_ordered_select_and_returns_empty_with_no_rows(sql: Sql) {
  match all() {
    tasks: List<Todo::Task> -> Assert::equal(tasks, [], "no rows decode to an empty list")
    e: Todo::TaskErr        -> Assert::check(false, "no-rows should decode to empty, not " + e.hint)
  }
  Assert::equal(sql.statements, ["SELECT id, title, done FROM todos ORDER BY id"], "all emits the ordered SELECT");
}

// `complete` emits the parameterized UPDATE ... RETURNING. An id that matches no
// row comes back empty — a domain `NotFound`, not a `Backend`.
test fn complete_emits_update_and_returns_not_found_for_unknown_id(sql: Sql) {
  match complete(404) {
    t: Todo::Task               -> Assert::check(false, "unknown id should yield NotFound")
    Todo::TaskErr::NotFound(id) -> Assert::equal(id, 404, "the unknown id is reported back as 404")
    Todo::TaskErr::Backend      -> Assert::check(false, "expected NotFound, not Backend")
  }
  Assert::equal(
    sql.statements,
    ["UPDATE todos SET done = 1 WHERE id = ? RETURNING id, title, done"],
    "complete emits the parameterized UPDATE ... RETURNING"
  );
}

// `remove` emits the parameterized DELETE. `execute` reports 0 rows affected by
// default, which the provider reads as "no such task" — a returned `NotFound`.
test fn remove_emits_delete_and_returns_not_found_when_nothing_matched(sql: Sql) {
  match remove(404) {
    ()                          -> Assert::check(false, "no rows affected should yield NotFound")
    Todo::TaskErr::NotFound(id) -> Assert::equal(id, 404, "the unknown id is reported back as 404")
    Todo::TaskErr::Backend      -> Assert::check(false, "expected NotFound, not Backend")
  }
  Assert::equal(sql.statements, ["DELETE FROM todos WHERE id = ?"], "remove emits the parameterized DELETE");
}

// When the DELETE matches a row, `remove` returns Unit. Seed the affected count
// to 1 to stand in for "one row deleted".
test fn remove_returns_unit_when_a_row_is_deleted(sql: Sql) {
  sql.set_affected(1);
  match remove(1) {
    ()               -> ()
    e: Todo::TaskErr -> Assert::check(false, "deleting an existing row should succeed: " + e.hint)
  }
  Assert::equal(sql.statements, ["DELETE FROM todos WHERE id = ?"], "remove emits the parameterized DELETE");
}
