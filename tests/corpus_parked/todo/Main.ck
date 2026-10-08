// Main — the entry actor and presentation. Spawns the store, drives it, and
// logs the snapshot. Rendering lives here, not in the store: presentation is
// the app's choice, so `Tasks` replies raw `Todo::Task`s and `Main` renders.
//
// The mutating replies land in `receive<Unit or Todo::TaskErr>` — a `Unit` ack,
// an error arm logs the failure: this is where a returned `TaskErr` is matched
// rather than raised. `Report`'s reply lands in `receive<List<Todo::Task, 12>>`
// (multi-typed receive).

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

actor Main {
  // An actor instance is started through the one generated lifecycle,
  // `Actor::start::<T>()`, which hands back the `ActorRef` the sends route
  // through (plan_actor_state.md §5; corpus/counter).
  fn spawn() -> Unit {
    let ts: ActorRef<Tasks::Tasks> = Actor::start::<Tasks::Tasks>();
    ts.send(Tasks::Cmd::Add("buy milk"));
    ts.send(Tasks::Cmd::Add("write the docs"));
    ts.send(Tasks::Cmd::Complete(1));
    ts.send(Tasks::Cmd::Report);
  }

  // The ack arm binds the `Unit` member of the reply union by type, the same
  // way the error arms bind theirs — `()` is not a pattern the parser reaches.
  fn receive<Unit or Todo::TaskErr>(r: Unit or Todo::TaskErr) effect Log -> Unit {
    match r {
      u: Unit                     -> { }
      Todo::TaskErr::NotFound(id) -> Log::error("no task with id " ++ Show::show(id))
      Todo::TaskErr::Full         -> Log::error("the list is full")
    }
  }

  fn receive<List<Todo::Task, 12>>(tasks: List<Todo::Task, 12>) effect Log -> Unit {
    for t in tasks { Log::info(render(t)); }
    stop()
  }
}

// --- Test: presentation ---------------------------------------------------

test fn render_uses_a_checkbox() effect Assert {
  Assert::equal(render(Todo::Task { id: 1, title: "ship it", done: true }),  "[x] ship it", "a done task renders checked");
  Assert::equal(render(Todo::Task { id: 2, title: "ship it", done: false }), "[ ] ship it", "an open task renders empty");
}
