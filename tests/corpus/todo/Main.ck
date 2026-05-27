// Main — the Todo application: how tasks are shown, what the program does, and
// the entry actor the runtime starts.
//
// This is the composition root. It is written entirely against the `Todo`
// module's contract (`Todo::Task`, `Todo::TaskErr`, the `TaskStore` effect) and
// never names a provider — the provider is bound per environment in
// `config.*.ck` (see Todo.ck). The runtime starts a project at `actor Main` in
// `Main.ck` (docs/modules.md · "The entry point"), which is why this actor lives
// in its own module rather than inside `Todo`.
//
// Cross-module references are fully qualified — there are no imports
// (docs/modules.md · "No `use` imports"). Type names carry their module
// (`Todo::Task`, `Todo::TaskErr`); effect names resolve project-globally
// (docs/effects.md · "Name uniqueness"), so `TaskStore` and `Log` stand alone.
//
// FAILURE MODEL (docs/errors.md): `TaskStore`'s accountable failure is the
// returned error `Todo::TaskErr`. It is NOT raised — so nothing here carries
// `effect Panic`, and nothing uses `catch`. Every fallible call is handled by an
// exhaustive `match`; propagation is explicit (`return e` in an error arm).
//
// Every construct is traceable to the design docs (cited inline); this file
// invents nothing. It is reference material, not a parser fixture.

mod Main

// --- Pure rendering -------------------------------------------------------
//
// No effect row: rendering a task to a line is a pure function (actors.md ·
// "Pure functions outside actors"), so it is trivially testable on its own.
// Presentation is the app's choice, not the domain's — another app over the
// same `TaskStore` could render tasks differently — so `render` lives here, not
// in `Todo`.
fn render(t: Todo::Task) -> String {
  let box = match t.done {
    true  -> "[x] "
    false -> "[ ] "
  };
  box + t.title
}

// --- The application flow -------------------------------------------------
//
// Seed two tasks, complete one, and render the list. Declares only `effect
// TaskStore` (the capability it uses): the store's implementation effects (`Sql`,
// etc.) are encapsulated behind `TaskStore`, and `Alloc<Ctx>` is the
// compiler-attached marker never spelled by hand (effect_alloc.md). There is no
// `Panic` in the row — `TaskErr` is RETURNED.
//
// Because errors do not propagate on their own (errors.md), each fallible
// `TaskStore` call is matched: the success arm binds the value (or discards it),
// and the error arm `return`s the `TaskErr`, which is what puts `or Todo::TaskErr`
// in this function's signature. The verbosity is the point — every place this
// flow can fail is visible at that place.
fn snapshot() -> List<String> or Todo::TaskErr effect TaskStore {
  let buy = match TaskStore::add("buy milk") {
    t: Todo::Task    -> t
    e: Todo::TaskErr -> return e
  };
  match TaskStore::add("write the Sql effect doc") {
    _: Todo::Task    -> ()                       // value not needed; both arms accounted for
    e: Todo::TaskErr -> return e
  };
  match TaskStore::complete(buy.id) {
    _: Todo::Task    -> ()
    e: Todo::TaskErr -> return e
  };
  match TaskStore::all() {
    tasks: List<Todo::Task> -> tasks.map((t: Todo::Task) => render(t))
    e: Todo::TaskErr        -> return e
  }
}

// --- Entry actor ----------------------------------------------------------
//
// `Main` runs the flow and logs each line. `snapshot()` returns
// `List<String> or Todo::TaskErr`, so the actor MATCHES it (errors.md): the
// success arm logs each line; the error arm logs the store failure instead of
// crashing. Handling the error here keeps it off `spawn`'s surface — `spawn`
// returns plain `Unit`. No `catch`, no `Panic`: a returned error is matched, not
// caught.
actor Main {
  spawn() -> Unit effect TaskStore, Log {
    match snapshot() {
      lines: List<String> -> for line in lines { Log::info(line); }
      e: Todo::TaskErr     -> Log::error("task store unavailable: " + e.hint)
    }
  }

  // Every actor carries a `test {}` block — no exceptions, leaf entry actor or
  // not (actors.md · "test"). `Main` has no state and nothing consumes its
  // mock, so the block is empty: the compiler infers an empty `spawn`, and
  // `test {}` is the whole ceremony (never the hollow `spawn() {}`). What
  // `Main` actually verifies is app-specific and lives in the `test fn`s below.
  test {}
}

// --- Tests: the interface's mock, resolved implicitly ----------------------
//
// In a test every effect resolves to the `test {}` mock declared on its
// interface — automatically, with no config and no binding. `TaskStore`'s mock
// is the in-memory store in Todo.ck. Testing is implicit precisely because the
// mock lives on the interface, so it stands in for whatever provider that
// interface resolves to in production (docs/effects.md · "Resolving an effect to
// a provider").
//
// A test receives each mock it touches *as a parameter*, and that parameter is
// the mock's `state`: `(store: TaskStore)` is the store's state. Setup is done
// with `seed fn`s; outcomes are inspected by MATCHING the returned value (errors
// are returned, not raised, so there is no `Panic` recorder and no `p.last`).
// Here the store needs no seeding, so `store` is named only to obtain the mock
// handle.

// Pure: no mock needed, constructs tasks directly.
test fn render_uses_a_checkbox() {
  Assert::equal(render(Todo::Task { id: 1, title: "ship it", done: true }),  "[x] ship it", "a done task renders with a checked box");
  Assert::equal(render(Todo::Task { id: 2, title: "ship it", done: false }), "[ ] ship it", "an open task renders with an empty box");
}

// The whole flow, through the in-memory store: add buy(1), add write(2),
// complete buy(1). `all()` returns insertion order (= id order), so the
// completed task renders first. `snapshot()` returns a union, so match it.
test fn snapshot_marks_the_completed_task(store: TaskStore) {
  match snapshot() {
    lines: List<String> -> {
      Assert::equal(lines[0], "[x] buy milk", "the completed task renders first");
      Assert::equal(lines[1], "[ ] write the Sql effect doc", "the open task renders second");
    }
    e: Todo::TaskErr -> Assert::check(false, "snapshot should succeed: " + e.hint)
  }
}

// Completing an id that was never stored RETURNS `NotFound` — verified by
// matching the returned value (not by inspecting a raised panic).
test fn complete_unknown_id_returns_not_found(store: TaskStore) {
  match TaskStore::complete(404) {
    t: Todo::Task               -> Assert::check(false, "expected NotFound for an unknown id")
    Todo::TaskErr::NotFound(id) -> Assert::equal(id, 404, "the unknown id is reported back as 404")
    Todo::TaskErr::Backend      -> Assert::check(false, "expected NotFound, not Backend")
  }
}
