// Tasks — the in-memory store actor and the `Cmd` protocol you speak to it.
// State is a bounded `List<Todo::Task, 12>`. Every mutating command replies
// `Unit or Todo::TaskErr` to its sender; `Report` replies the raw task list and
// stops. The `12` bound is enforced here: the 13th `Add` returns `TaskErr::Full`
// — a returned value, not a raise.
//
// The message type is defined OUTSIDE the actor block so both sides agree on
// the type and its size (CLAUDE.md · the actor model); the SENDER (mod Main)
// names it `Tasks::Cmd`.

mod Tasks

data Cmd {
  Add(String),
  Complete(i64),
  Report,
}

actor Tasks {
  // An actor's persistent state IS its actor-scope `let mut` bindings — there is
  // no separate `state { }` construct on an actor (plan_actor_state.md §1/§2:
  // "a `let mut` binding lives in the allocation of its lexical scope"). Each
  // lives in the actor's region and is mutated with the one mutation operator,
  // `mut … with` — there is no bare-`=` reassignment in CkLang (docs/actors.md).
  // The empty list carries its pin: a bare `[]` has no element to synthesize
  // from (plan_values_02.md §2a · E0713).
  let mut items:   List<Todo::Task, 12> = []::<Todo::Task, 12>;
  let mut next_id: i64                  = 1;

  fn spawn() -> Unit {}

  fn receive<Cmd>(msg: Cmd) -> Unit {
    match msg {
      Cmd::Add(title) -> match items.len() < 12 {
        true  -> {
          items.append(Todo::Task { id: next_id, title: title, done: false });
          mut next_id with (next_id + 1);
          sender.send(())
        }
        false -> sender.send(Todo::TaskErr::Full("the todo list holds at most 12 tasks"))
      }

      Cmd::Complete(id) -> match items.filter((t: Todo::Task) => t.id == id).len() > 0 {
        true  -> {
          mut items with (items.map((t: Todo::Task) => match t.id == id {
            true  -> t with { done: true }
            false -> t
          }));
          sender.send(())
        }
        false -> sender.send(Todo::TaskErr::NotFound(id, "no task with id " ++ Show::show(id)))
      }

      Cmd::Report -> {
        sender.send(items);
        stop()
      }
    }
  }

  test {
    let mut items:   List<Todo::Task, 12> = []::<Todo::Task, 12>;
    let mut next_id: i64                  = 1;

    fn spawn() -> Unit {}

    fn receive<Cmd>(msg: Cmd) -> Unit {
      match msg {
        Cmd::Add(title) -> match items.len() < 12 {
          true  -> {
            items.append(Todo::Task { id: next_id, title: title, done: false });
            mut next_id with (next_id + 1);
            sender.send(())
          }
          false -> sender.send(Todo::TaskErr::Full("the todo list holds at most 12 tasks"))
        }

        Cmd::Complete(id) -> match items.filter((t: Todo::Task) => t.id == id).len() > 0 {
          true  -> {
            mut items with (items.map((t: Todo::Task) => match t.id == id {
              true  -> t with { done: true }
              false -> t
            }));
            sender.send(())
          }
          false -> sender.send(Todo::TaskErr::NotFound(id, "no task with id " ++ Show::show(id)))
        }

        Cmd::Report -> {
          sender.send(items);
          stop()
        }
      }
    }
  }
}

// --- Tests: drive the store, read its state -------------------------------

test fn adds_accumulate(ts: Tasks) effect Assert {
  ts.send(Cmd::Add("buy milk"));
  ts.send(Cmd::Add("write the docs"));
  Assert::equal(ts.items.len(), 2, "two adds leave two tasks");
  Assert::equal(ts.items[0].title, "buy milk", "insertion order is preserved");
}

test fn complete_marks_the_task_done(ts: Tasks) effect Assert {
  ts.send(Cmd::Add("buy milk"));
  ts.send(Cmd::Complete(1));
  Assert::equal(ts.items[0].done, true, "completing id 1 marks it done");
}

test fn the_bound_is_twelve(ts: Tasks) effect Assert {
  let titles: List<String, 13> = ["t01","t02","t03","t04","t05","t06","t07","t08","t09","t10","t11","t12","t13"];
  for t in titles { ts.send(Cmd::Add(t)); }
  Assert::equal(ts.items.len(), 12, "the 13th add is rejected — the list holds at most 12");
}

test fn exchange_is_observable(meta: MetaStream) {
  let ts = Actor::start::<Tasks>();
  ts.send(Cmd::Add("buy milk"));
  ts.send(Cmd::Report);

  Assert::any(meta.events, (e: MetaEvent) => e is MessageSent { type_name: "Cmd", .. },
    "a Cmd was sent to the store");
  Assert::any(meta.events, (e: MetaEvent) => e is ActorDespawned { .. },
    "the store stopped after reporting");
}
