// Main — the entry actor and presentation. Spawns the store, drives it, and
// logs the snapshot. Rendering lives here, not in the store: presentation is
// the app's choice, so `Tasks` replies raw `Todo::Task`s and `Main` renders.
//
// The mutating replies land in `receive<Unit or Todo::TaskErr>` — `()` acks, an
// error arm logs the failure: this is where a returned `TaskErr` is matched
// rather than raised. `Report`'s reply lands in `receive<List<Todo::Task, 12>>`
// (multi-typed receive).

mod Main

fn render(t: Todo::Task) -> String {
  match t.done {
    true  -> "[x] " ++ t.title
    false -> "[ ] " ++ t.title
  }
}

actor Main {
  fn spawn() -> Unit {
    let ts = Tasks::spawn();
    ts.send(Tasks::Cmd::Add("buy milk"));
    ts.send(Tasks::Cmd::Add("write the docs"));
    ts.send(Tasks::Cmd::Complete(1));
    ts.send(Tasks::Cmd::Report);
  }

  fn receive<Unit or Todo::TaskErr>(r) {
    match r {
      ()                          -> ()
      Todo::TaskErr::NotFound(id) -> Log::error("no task with id " ++ Show::show(id))
      Todo::TaskErr::Full         -> Log::error("the list is full")
    }
  }

  fn receive<List<Todo::Task, 12>>(tasks) {
    for t in tasks { Log::info(render(t)); }
    stop()
  }

  test {}
}

// --- Test: presentation ---------------------------------------------------

test fn render_uses_a_checkbox() {
  Assert::equal(render(Todo::Task { id: 1, title: "ship it", done: true }),  "[x] ship it", "a done task renders checked");
  Assert::equal(render(Todo::Task { id: 2, title: "ship it", done: false }), "[ ] ship it", "an open task renders empty");
}
