// Main — the Todo app over the `TaskStore` capability. Same behaviour as the
// actor-native `todo/`, but the store is a synchronous effect: calls return
// `... or TaskErr` and every fallible one is matched. The app never names a
// provider — resolution binds `TodoMem` because it is the only one.

mod Main

// The checkbox prefix is four characters wide, so a rendered line is four wider
// than the title it wraps: `String<64> ++ String<4>` synthesizes `String<68>`,
// and manifest typing means the signature says so rather than a bare `String`
// (which is `String<64>` — too narrow by exactly the prefix).
fn render(t: Todo::Task) -> String<68> {
  match t.done {
    true  -> "[x] " ++ t.title
    false -> "[ ] " ++ t.title
  }
}

// Seed two tasks, complete one, render the list. Each fallible call is matched;
// the error arm `return`s the `TaskErr`, which is what puts `or Todo::TaskErr`
// on this signature.
fn snapshot() -> List<String, 12> or Todo::TaskErr effect TaskStore {
  match TaskStore::add("buy milk") {
    t: Todo::Task    -> { }
    e: Todo::TaskErr -> { return e; }
  };
  match TaskStore::add("write the docs") {
    t: Todo::Task    -> { }
    e: Todo::TaskErr -> { return e; }
  };
  match TaskStore::complete(1) {
    u: Unit          -> { }
    e: Todo::TaskErr -> { return e; }
  };
  TaskStore::all().map((t: Todo::Task) => render(t))
}

actor Main {
  fn spawn() -> Unit effect Log {
    match snapshot() {
      lines: List<String, 12> -> { for line in lines { Log::info(line); } }
      e: Todo::TaskErr        -> Log::error("task store failed: " ++ e.hint)
    }
  }

  test {}
}

// --- Tests: TaskStore resolves to its in-memory mock automatically ---------

test fn render_uses_a_checkbox() effect Assert {
  Assert::equal(render(Todo::Task { id: 1, title: "ship it", done: true }),  "[x] ship it", "a done task renders checked");
  Assert::equal(render(Todo::Task { id: 2, title: "ship it", done: false }), "[ ] ship it", "an open task renders empty");
}

test fn snapshot_marks_the_completed_task(store: TaskStore) effect Assert {
  match snapshot() {
    lines: List<String, 12> -> {
      Assert::equal(lines[0], "[x] buy milk", "the completed task renders first");
      Assert::equal(lines[1], "[ ] write the docs", "the open task renders second");
    }
    e: Todo::TaskErr -> Assert::check(false, "snapshot should succeed: " ++ e.hint)
  }
}

test fn complete_unknown_id_returns_not_found(store: TaskStore) effect TaskStore, Assert {
  match TaskStore::complete(404) {
    u: Unit                     -> Assert::check(false, "expected NotFound for an unknown id")
    Todo::TaskErr::NotFound(id) -> Assert::equal(id, 404, "the unknown id is reported back as 404")
    Todo::TaskErr::Full         -> Assert::check(false, "expected NotFound, not Full")
  }
}

test fn thirteenth_add_returns_full(store: TaskStore) effect TaskStore, Assert {
  let titles: List<String, 12> = ["t01","t02","t03","t04","t05","t06","t07","t08","t09","t10","t11","t12"];
  for t in titles { TaskStore::add(t); }
  match TaskStore::add("one too many") {
    t: Todo::Task              -> Assert::check(false, "the 13th add should be Full")
    Todo::TaskErr::Full        -> { }
    Todo::TaskErr::NotFound(_) -> Assert::check(false, "expected Full, not NotFound")
  }
}
