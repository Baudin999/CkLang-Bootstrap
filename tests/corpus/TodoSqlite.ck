// TodoSqlite — the production provider for the `TaskStore` capability, backed
// by an embedded SQLite database.
//
// This is the companion to `todo.ck`. The app there depends only on the
// `TaskStore` effect; this module is the layer that turns each `TaskStore`
// operation into SQL and back. It is selected per environment (the dev/prod
// infra-as-code choice), never named by the application — see
// docs/stdlib/effect_sql.md · "Composition and encapsulation".
//
// It is a `mod ... provides` (stateless): the connection and the SQLite engine
// live inside the `Sql` provider beneath it (docs/effects.md · "Module
// providers vs actor providers"); this layer is pure translation. Schema and
// migrations are a separate concern — this provider assumes a `todos` table:
//
//     CREATE TABLE todos (id INTEGER PRIMARY KEY, title TEXT NOT NULL, done INTEGER NOT NULL)
//
// Canonical source path would be `Providers/TodoSqlite.ck` (modules.md:
// filename matches module name); kept flat here to sit beside the app.

mod TodoSqlite provides TaskStore

// --- Operations -----------------------------------------------------------
//
// Each op declares `effect Sql` — which is exactly what `TaskStore`'s budget
// permits (`effect TaskStore permits Sql`, todo.ck). `Panic` is the ambient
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
    []      -> Panic::raise(Todo::TaskErr::NotFound(id), "no task has id " + id.show())
  }
}

fn remove(id: i64) -> Unit or Todo::TaskErr effect Sql, Panic {
  catch(e: Err<SqlErr>) {
    Panic::raise(Todo::TaskErr::Backend(e.hint), "could not remove task", e)
  }
  let affected = Sql::execute("DELETE FROM todos WHERE id = ?", [SqlValue::Int(id)]);
  match affected {
    0 -> Panic::raise(Todo::TaskErr::NotFound(id), "no task has id " + id.show())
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
