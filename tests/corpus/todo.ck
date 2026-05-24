// Todo — a task list backed by a swappable store, shown three layers deep.
//
// This file is the *application*: it depends only on the domain effect
// `TaskStore` and is fully runnable against that effect's in-memory mock (the
// tests at the bottom do exactly that). It never mentions SQL, sockets, or
// files. WHERE the tasks actually live is a provider choice resolved per
// environment — the production provider is `mod TodoSqlite provides TaskStore`
// in `TodoSqlite.ck`, which translates these operations into SQL against an
// embedded SQLite database.
//
// Every construct is traceable to the design docs (cited inline); this file
// invents nothing. It is reference material, not a parser fixture.

mod Todo

// --- Domain data ----------------------------------------------------------
//
// A task is a plain product type (docs/records.md). `traits Equals` auto-derives
// field-by-field equality (records.md: "Equals and Hash are auto-derived"),
// which the NotFound test below relies on. `title: String` is the non-empty
// String type (docs/types.md): a task with an empty title is rejected at the
// type level — `TaskStore::add("")` is a compile error, because `""` has type
// `EmptyString`, not `String`.
record Task traits Equals {
  id:    i64,
  title: String,
  done:  Bool,
}

// The domain error. `NotFound` is the only thing the store logic itself can go
// wrong about; `Backend` is how a real provider surfaces an underlying storage
// failure (the SQLite provider maps `SqlErr` into it — see TodoSqlite.ck). The
// in-memory mock below never raises `Backend`, because a Map cannot be "down".
data TaskErr traits Equals {
  NotFound(i64),
  Backend(String),
}

// --- The capability: an interface, a budget, and a mock -------------------
//
// `TaskStore` is the application's seam. It is a *composed* effect: its
// production provider is built out of a lower effect (`Sql`), so it declares a
// `permits` capability budget (docs/effects.md · "The capability budget").
// `permits Sql` says a TaskStore provider may compose `Sql` and nothing else —
// `Sql` in turn `permits File, Net, Async, Rand, Log`. The app sees only
// `TaskStore`; the budget bounds what each layer beneath it may reach for.
//
// Contract operations are rowless — the capability *is* the effect (effects.md
// · "Effects that compose — encapsulation"). The provider, not this
// declaration, carries the `effect Sql` row.
effect TaskStore permits Sql {

  /// <summary>Add a new task with the given title; the store assigns its id.</summary>
  /// <param name="title">The task text. Non-empty by the `String` type.</param>
  /// <returns>The stored task, with its assigned id and `done = false`.</returns>
  /// <raises name="TaskErr::Backend">When the underlying store fails.</raises>
  fn add(title: String) -> Task or TaskErr

  /// <summary>List every task, in insertion order (which equals id order).</summary>
  /// <returns>All stored tasks; empty if none.</returns>
  /// <raises name="TaskErr::Backend">When the underlying store fails.</raises>
  fn all() -> List<Task> or TaskErr

  /// <summary>Mark the task with this id done; returns the updated task.</summary>
  /// <param name="id">The id of the task to complete.</param>
  /// <returns>The task after completion.</returns>
  /// <raises name="TaskErr::NotFound">When no task has this id.</raises>
  /// <raises name="TaskErr::Backend">When the underlying store fails.</raises>
  fn complete(id: i64) -> Task or TaskErr

  /// <summary>Delete the task with this id.</summary>
  /// <param name="id">The id of the task to delete.</param>
  /// <returns>Unit on success.</returns>
  /// <raises name="TaskErr::NotFound">When no task has this id.</raises>
  /// <raises name="TaskErr::Backend">When the underlying store fails.</raises>
  fn remove(id: i64) -> Unit or TaskErr

  // The mandatory in-memory mock (effects.md · "The test block"). It is a real
  // store: a Map keyed by id, with an auto-incrementing counter. Tests get a
  // fresh instance per invocation, so they are isolated by construction.
  test {
    state {
      rows:    Map<i64, Task> = Map::new(),
      next_id: i64            = 1,
    }

    fn add(title: String) -> Task or TaskErr {
      let task = Task { id: next_id, title: title, done: false };
      rows.set(next_id, task);
      next_id = next_id + 1;
      task
    }

    fn all() -> List<Task> or TaskErr {
      rows.values()
    }

    fn complete(id: i64) -> Task or TaskErr {
      // `Map` lookup return-shape is pending (type_collections.md); the
      // contains-then-index form stays agnostic to whichever shape lands.
      match rows.contains(id) {
        false -> Panic::raise(TaskErr::NotFound(id), "no task has id " + id.show())
        true  -> {
          let done_task = rows[id] with { done: true };
          rows.set(id, done_task);
          done_task
        }
      }
    }

    fn remove(id: i64) -> Unit or TaskErr {
      match rows.contains(id) {
        false -> Panic::raise(TaskErr::NotFound(id), "no task has id " + id.show())
        true  -> { rows.remove(id); }
      }
    }

    // Test-only inspection (effects.md: `seed fn` is setup/inspection, not part
    // of the production contract).
    seed fn count() -> i64 { next_id - 1 }
  }
}

// --- Pure rendering -------------------------------------------------------
//
// No effect row: rendering a task to a line is a pure function (actors.md ·
// "Pure functions outside actors"), so it is trivially testable on its own.
fn render(t: Task) -> String {
  let box = match t.done {
    true  -> "[x] "
    false -> "[ ] "
  };
  box + t.title
}

// --- The application flow -------------------------------------------------
//
// Seed two tasks, complete one, and render the list. Declares `effect TaskStore`
// (the capability it uses) and `Panic` (it propagates `TaskErr` rather than
// catching it — errors.md). Note it does NOT declare `Sql`, `File`, or `Alloc`:
// the store's implementation effects are encapsulated behind `TaskStore`, and
// `Alloc<Ctx>` is the compiler-attached marker that is never spelled by hand
// (effect_alloc.md).
fn snapshot() -> List<String> or TaskErr effect TaskStore, Panic {
  let buy = TaskStore::add("buy milk");
  TaskStore::add("write the Sql effect doc");
  TaskStore::complete(buy.id);                 // implicit propagation if it raised
  TaskStore::all().map((t) => render(t))
}

// --- Entry actor ----------------------------------------------------------
//
// `Main` runs the flow and logs each line. The `catch` handles a storage
// failure at the top of the app (errors.md · catch), so a `Backend` error logs
// instead of crashing the program; handling it here subtracts `TaskErr` from
// the surface, which is why `spawn` returns plain `Unit`.
actor Main {
  spawn() -> Unit effect TaskStore, Log, Panic {
    catch(e: Err<TaskErr>) { Log::error("task store unavailable: " + e.hint) }
    for line in snapshot() { Log::info(line); }
  }

  // OPEN QUESTION (same one flagged in greeter.ck): actors.md says every actor
  // must include a `test { }` mock, but for a leaf entry actor like `Main` —
  // which nothing spawns or sends to — the doc's own minimal example is the
  // hollow `test { spawn() {} }`. The flow is tested through `snapshot()`
  // below instead, so no meaningful Main mock exists to write; left out rather
  // than written hollow.
}

// --- Tests: the mock, auto-selected ---------------------------------------
//
// In a test the `TaskStore` effect resolves to its built-in mock automatically.
// Naming `(store: TaskStore)` gives a handle to that mock; `(p: Panic)` gives
// the Panic mock so a test can inspect the raised envelope (effects.md ·
// "Mocks as parameters", and the `Panic` seed pattern from effect_panic.md).

// Pure: no mock needed, constructs tasks directly.
test fn render_uses_a_checkbox() {
  expect::equal(render(Task { id: 1, title: "ship it", done: true }),  "[x] ship it");
  expect::equal(render(Task { id: 2, title: "ship it", done: false }), "[ ] ship it");
}

// The whole flow, through the in-memory store: add buy(1), add write(2),
// complete buy(1). `all()` returns insertion order (= id order), so the
// completed task renders first.
test fn snapshot_marks_the_completed_task(store: TaskStore) {
  let lines = snapshot();
  expect::equal(lines[0], "[x] buy milk");
  expect::equal(lines[1], "[ ] write the Sql effect doc");
}

// Completing an id that was never stored raises `NotFound` — verified by
// inspecting the recorded Panic envelope (effect_panic.md test pattern).
test fn complete_unknown_id_raises_not_found(store: TaskStore, p: Panic) {
  TaskStore::complete(404);
  match p.seed.last_err() {
    Err<TaskErr> { payload, .. } -> assert(payload == TaskErr::NotFound(404))
    NoCause                      -> Panic::raise(
                                      AssertFailed { predicate: "complete(404) should raise" },
                                      "expected complete on an unknown id to raise NotFound"
                                    )
  }
}
