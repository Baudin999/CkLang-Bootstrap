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
// (docs/effects.md · "Name uniqueness"), so `TaskStore`, `Log`, and `Panic`
// stand alone.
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
// Seed two tasks, complete one, and render the list. Declares `effect TaskStore`
// (the capability it uses) and `Panic` (it propagates `TaskErr` rather than
// catching it — errors.md). Note it does NOT declare `Sql`, `File`, or `Alloc`:
// the store's implementation effects are encapsulated behind `TaskStore`, and
// `Alloc<Ctx>` is the compiler-attached marker that is never spelled by hand
// (effect_alloc.md).
fn snapshot() -> List<String> or Todo::TaskErr effect TaskStore, Panic {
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
    catch(e: Err<Todo::TaskErr>) { Log::error("task store unavailable: " + e.hint) }
    for line in snapshot() { Log::info(line); }
  }

  // Every actor carries a `test {}` block — no exceptions, leaf entry actor or
  // not (actors.md · "test"). `Main` has no state and nothing consumes its
  // mock, so the block is empty: the compiler infers an empty `spawn`, and
  // `test {}` is the whole ceremony (never the hollow `spawn() {}`). What
  // `Main` actually verifies is app-specific and lives in the `test fn`s below
  // — here, that the flow renders in id order and that an unknown id raises.
  test {}
}

// --- Tests: the interface's mock, resolved implicitly ----------------------
//
// In a test every effect resolves to the `test {}` mock declared on its
// interface — automatically, with no config and no binding. `TaskStore`'s mock
// is the in-memory store in Todo.ck; `Panic`'s mock is the failure recorder in
// effect_panic.md. Testing is implicit precisely because the mock lives on the
// interface, so it stands in for whatever provider that interface resolves to
// in production (docs/effects.md · "Resolving an effect to a provider").
//
// A test receives each mock it touches *as a parameter*, and that parameter is
// the mock's `state`: `(store: TaskStore)` is the store's state, `(p: Panic)` is
// the Panic recorder's state. Setup is done with `seed fn`s; inspection is done
// by reading the state's fields and calling `assert`. (A `seed fn` only ever
// seeds — it never reads anything back.) Here the store needs no seeding, so
// `store` is named only to obtain the mock handle; `p.last` is the last error
// Panic recorded (effect_panic.md).

// Pure: no mock needed, constructs tasks directly.
test fn render_uses_a_checkbox() {
  expect::equal(render(Todo::Task { id: 1, title: "ship it", done: true }),  "[x] ship it");
  expect::equal(render(Todo::Task { id: 2, title: "ship it", done: false }), "[ ] ship it");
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
  match p.last {
    Err<Todo::TaskErr> { payload, .. } -> assert(payload == Todo::TaskErr::NotFound(404))
    NoCause                            -> assert(false, "expected complete(404) to raise NotFound")
  }
}
