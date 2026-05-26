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
// Conformance says "this could be a TaskStore"; with no competing provider, it
// simply *is* the one — nothing to configure.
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
// Each op declares `effect Sql` — which is exactly what `TaskStore`'s budget
// permits (`effect TaskStore permits Sql`, Todo.ck). `Panic` is the ambient
// failure transport and is not part of any `permits` budget (effects.md). No
// `File`, `Net`, or `Alloc` appears here: those live one layer down, inside the
// `Sql` provider, encapsulated behind `Sql::query` / `Sql::execute`.
//
// Parameters bind positionally through `?` placeholders — never interpolated
// into the SQL — so injection is structurally impossible (effect_sql.md).
//
// A `catch` at the top of each op maps a low-level `SqlErr` into the domain's
// `TaskErr::Backend`, chaining the original as the `cause` (errors.md · the
// three-argument `Panic::raise`). `complete` and `remove` additionally raise
// `TaskErr::NotFound` from an empty result / zero rows affected — a domain
// outcome, not a storage failure.

fn add(title: String) -> Todo::Task or Todo::TaskErr effect Sql, Panic {
  catch(e: Err<SqlErr>) {
    Panic::raise(Todo::TaskErr::Backend(e.hint), "could not add task", e)
  }
  let rows = Sql::query(
    "INSERT INTO todos (title, done) VALUES (?, 0) RETURNING id, title, done",
    [SqlValue::Text(title)]
  );
  match rows {
    [r, ..] -> decode_task(r)
    []      -> Panic::raise(
                 Todo::TaskErr::Backend("INSERT ... RETURNING produced no row"),
                 "insert did not return the stored row"
               )
  }
}

fn all() -> List<Todo::Task> or Todo::TaskErr effect Sql, Panic {
  catch(e: Err<SqlErr>) {
    Panic::raise(Todo::TaskErr::Backend(e.hint), "could not list tasks", e)
  }
  let rows = Sql::query("SELECT id, title, done FROM todos ORDER BY id", []);
  rows.map((r) => decode_task(r))
}

fn complete(id: i64) -> Todo::Task or Todo::TaskErr effect Sql, Panic {
  catch(e: Err<SqlErr>) {
    Panic::raise(Todo::TaskErr::Backend(e.hint), "could not complete task", e)
  }
  let rows = Sql::query(
    "UPDATE todos SET done = 1 WHERE id = ? RETURNING id, title, done",
    [SqlValue::Int(id)]
  );
  match rows {
    [r, ..] -> decode_task(r)
    []      -> Panic::raise(Todo::TaskErr::NotFound(id), "no task has id " + Show::show(id))
  }
}

fn remove(id: i64) -> Unit or Todo::TaskErr effect Sql, Panic {
  catch(e: Err<SqlErr>) {
    Panic::raise(Todo::TaskErr::Backend(e.hint), "could not remove task", e)
  }
  let affected = Sql::execute("DELETE FROM todos WHERE id = ?", [SqlValue::Int(id)]);
  match affected {
    0 -> Panic::raise(Todo::TaskErr::NotFound(id), "no task has id " + Show::show(id))
    _ -> ()
  }
}

// --- Row decoding (private helpers) ---------------------------------------
//
// Not in any public surface, so no docstrings required (modules.md). These are
// pure except that they raise `SqlErr` on a malformed row, so they carry only
// `effect Panic`. They turn the dynamically-typed cells of a `Row`
// (effect_sql.md) into the statically-typed fields of a `Task`.

fn decode_task(row: Row) -> Todo::Task or SqlErr effect Panic {
  Todo::Task {
    id:    decode_int(row, "id"),
    title: decode_text(row, "title"),
    done:  decode_done(row, "done"),
  }
}

fn cell(row: Row, col: String) -> SqlValue or SqlErr effect Panic {
  match row.cells.contains(col) {
    true  -> row.cells[col]
    false -> Panic::raise(
               SqlErr::StatementFailed("result row has no column '" + col + "'"),
               "expected the projection to include " + col
             )
  }
}

fn decode_int(row: Row, col: String) -> i64 or SqlErr effect Panic {
  match cell(row, col) {
    SqlValue::Int(n) -> n
    _                -> Panic::raise(
                          SqlErr::TypeMismatch { column: col, expected: "integer" },
                          "column " + col + " was not an integer"
                        )
  }
}

// A `TEXT` cell is `SqlValue::Text(String or EmptyString)` — the String/
// EmptyString split (type_strings.md) forces the empty case to be handled
// rather than silently flowing into a non-empty `Task.title`.
fn decode_text(row: Row, col: String) -> String or SqlErr effect Panic {
  match cell(row, col) {
    SqlValue::Text(t: String)   -> t
    SqlValue::Text(EmptyString) -> Panic::raise(
                                     SqlErr::TypeMismatch { column: col, expected: "non-empty text" },
                                     "column " + col + " was empty"
                                   )
    _                           -> Panic::raise(
                                     SqlErr::TypeMismatch { column: col, expected: "text" },
                                     "column " + col + " was not text"
                                   )
  }
}

// SQLite has no boolean type; `done` is stored as the integer 0 or 1.
fn decode_done(row: Row, col: String) -> Bool or SqlErr effect Panic {
  match cell(row, col) {
    SqlValue::Int(0) -> false
    SqlValue::Int(_) -> true
    _                -> Panic::raise(
                          SqlErr::TypeMismatch { column: col, expected: "integer flag (0 or 1)" },
                          "column " + col + " was not an integer flag"
                        )
  }
}

// --- Tests: the provider against the `Sql` stub-recorder -------------------
//
// effect_sql.md ("The test mock") is explicit that the SQLite provider — not
// the app — is where the `Sql` mock earns its keep. The mock is a
// *stub-and-recorder*: it records every statement handed to it and returns rows
// a test seeds. So the thing under test here is the *infrastructure* contract:
// WHICH statement each operation emits (parameterized, never interpolated), and
// HOW each maps an empty result / affected-count into the domain.
//
// Each test receives the mocks it touches as parameters, and a parameter IS the
// mock's `state`: `(sql: Sql)` is the recorder's state (its `statements` list,
// its `affected` count), `(p: Panic)` is the Panic recorder's state. Setup uses
// `seed fn`s (`sql.set_affected(n)` seeds the count `execute` will report);
// inspection reads the state's fields (`sql.statements`, `p.last`) and calls
// `assert`. A `seed fn` only ever seeds — it never reads anything back. The
// provider's own ops are same-module, so they are called unqualified (`add`,
// `all`, ...); their internal `Sql::query` / `Sql::execute` route to `sql`.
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
// seeded, RETURNING is empty — the provider's own guard turns that into a
// domain `Backend`, not a crash.
test fn add_emits_parameterized_insert_and_guards_empty_returning(sql: Sql, p: Panic) {
  add("buy milk");
  expect::equal(
    sql.statements,
    ["INSERT INTO todos (title, done) VALUES (?, 0) RETURNING id, title, done"]
  );
  match p.last {
    Err<Todo::TaskErr> { payload: Todo::TaskErr::Backend(_), .. } -> ()
    _ -> assert(false, "expected add with an empty RETURNING set to raise Backend")
  }
}

// `all` emits the ordered SELECT. With no rows seeded the result is empty, which
// decodes to an empty list and raises nothing.
test fn all_emits_ordered_select_and_returns_empty_with_no_rows(sql: Sql) {
  let tasks = all();
  expect::equal(sql.statements, ["SELECT id, title, done FROM todos ORDER BY id"]);
  expect::equal(tasks, []);
}

// `complete` emits the parameterized UPDATE ... RETURNING. An id that matches no
// row comes back empty — a domain `NotFound`, not a `Backend`.
test fn complete_emits_update_and_raises_not_found_for_unknown_id(sql: Sql, p: Panic) {
  complete(404);
  expect::equal(
    sql.statements,
    ["UPDATE todos SET done = 1 WHERE id = ? RETURNING id, title, done"]
  );
  match p.last {
    Err<Todo::TaskErr> { payload, .. } -> assert(payload == Todo::TaskErr::NotFound(404))
    NoCause                            -> assert(false, "expected complete(404) on an unknown id to raise NotFound")
  }
}

// `remove` emits the parameterized DELETE. `execute` reports 0 rows affected by
// default, which the provider reads as "no such task" — a `NotFound`.
test fn remove_emits_delete_and_raises_not_found_when_nothing_matched(sql: Sql, p: Panic) {
  remove(404);
  expect::equal(sql.statements, ["DELETE FROM todos WHERE id = ?"]);
  match p.last {
    Err<Todo::TaskErr> { payload, .. } -> assert(payload == Todo::TaskErr::NotFound(404))
    NoCause                            -> assert(false, "expected remove of an absent id to raise NotFound")
  }
}

// When the DELETE matches a row, `remove` returns Unit and raises nothing. Seed
// the affected count to 1 to stand in for "one row deleted".
test fn remove_returns_unit_when_a_row_is_deleted(sql: Sql, p: Panic) {
  sql.set_affected(1);
  remove(1);
  expect::equal(sql.statements, ["DELETE FROM todos WHERE id = ?"]);
  match p.last {
    NoCause       -> ()
    Err<_> { .. } -> assert(false, "remove of an existing id should not raise")
  }
}
