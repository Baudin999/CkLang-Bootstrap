// Todo — the domain and the store *contract*: what a task is, how the store can
// fail, and the `TaskStore` capability that hides where tasks actually live.
//
// This module is the shared seam of the app. It holds no policy and no entry
// point — only the data and the capability that two independent sides agree on:
//
//   - the application (`Main.ck`) is written against `TaskStore`, and runs
//     against the in-memory mock below in tests;
//   - the production provider (`TodoSqlite.ck`) implements `TaskStore` over an
//     embedded SQLite database.
//
// Neither side names the other. The app names the `TaskStore` interface;
// `TodoSqlite` declares `provides TaskStore`. Because that is the *only*
// implementation of `TaskStore` in the build, the interface resolves to it
// automatically — no config entry, no tie to break (docs/effects.md ·
// "Resolving an effect to a provider"). Config earns its place only when an
// effect has several implementations: `config.dev.ck` beside this file selects
// among the multiple providers of `Sql` and `Log`, never of `TaskStore`.
//
// In tests, `TaskStore` resolves to the `test {}` mock below automatically —
// testing is implicit, routed through the interface, so there is no
// test-environment config to write. A test that wants a handle to the mock
// names it as a parameter (`store: TaskStore`); see Main.ck.
//
// (The app could instead drop the seam and name the concrete `TodoSqlite` in its
// rows, calling `TodoSqlite::add(...)` directly — also valid, also unhidden —
// but then the mock could not stand in for it, so an app that wants to be tested
// against in-memory state keeps the interface.)
//
// Every construct is traceable to the design docs (cited inline); this file
// invents nothing. It is reference material, not a parser fixture.

mod Todo

// --- Domain data ----------------------------------------------------------
//
// A task is a plain product type (docs/records.md). `composes Equals` auto-derives
// field-by-field equality (records.md: "Equals and Hash are auto-derived"),
// which the NotFound test in Main.ck relies on. `title: String` is the non-empty
// String type (docs/types.md): a task with an empty title is rejected at the
// type level — `TaskStore::add("")` is a compile error, because `""` has type
// `EmptyString`, not `String`.
record Task composes Equals {
  id:    i64,
  title: String,
  done:  Bool,
}

// The domain error. It `composes Error` (docs/stdlib/type_err.md), which contributes
// the `hint`/`site`/`stacktrace`/`cause` header to every variant — so variants are
// bare by default and the descriptive detail lives in the mandatory `hint`
// (docs/types.md · "Error variant shape: bare by default"). `NotFound` keeps a
// payload because the id is caller-actionable — a test matches it
// (`NotFound(id) -> Assert::equal(id, 404, ...)` in Main.ck), it is not merely echoed in the
// hint. `Backend` is bare: a real provider's underlying failure (the SQLite
// provider maps `SqlErr` into it — see TodoSqlite.ck) goes into `cause`, its
// message into the `hint`, so there is nothing for a payload to duplicate. The
// in-memory mock below never returns `Backend`, because a Map cannot be "down".
data TaskErr composes Error {
  NotFound(i64),
  Backend,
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
      // NotFound is an accounted-for outcome, so it is RETURNED as the error
      // arm of the union (errors.md) — never raised. Each arm of the trailing
      // `match` yields the function's result: a `TaskErr` or a `Task`.
      match rows.contains(id) {
        false -> TaskErr::NotFound(id, "no task has id " + Show::show(id))
        true  -> {
          let done_task = rows[id] with { done: true };
          rows.set(id, done_task);
          done_task
        }
      }
    }

    fn remove(id: i64) -> Unit or TaskErr {
      match rows.contains(id) {
        false -> TaskErr::NotFound(id, "no task has id " + Show::show(id))
        true  -> { rows.remove(id); }
      }
    }

    // No `seed fn` is needed here: these tests populate the store through the
    // effect itself (`TaskStore::add`). A `seed fn` is *setup only* — it seeds
    // this `state` (or, for a real provider, a real database) before a test
    // runs; it is never used to read results back. Tests inspect by reading the
    // mock's `state` directly (the test receives it as a parameter) — see the
    // tests in Main.ck.
  }
}
