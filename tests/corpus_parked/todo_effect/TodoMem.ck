// TodoMem — the production provider for `TaskStore`. In-memory needs runtime
// state, so it is an `actor` provider, not a `mod` (effects.md · "Module
// providers vs actor providers"). It is the only `provides TaskStore` in the
// build, so the interface resolves to it with no config.
//
// Its bodies mirror the mock in Store.ck because both are in-memory — that is
// the whole point of the seam: a SQLite sibling would `provides TaskStore` here
// instead, and the app and tests would not change a line.

mod TodoMem

actor TodoMem provides TaskStore {
  // An actor's persistent state IS its actor-scope `let mut` bindings — there is
  // no separate `state { }` construct on an actor (plan_actor_state.md §1/§2:
  // "a `let mut` binding lives in the allocation of its lexical scope"). Each
  // lives in the actor's region and is mutated with the one mutation operator,
  // `mut … with`. The empty list carries its pin because a bare `[]` has no
  // element to synthesize from (plan_values_02.md §2a · E0713).
  let mut items:   List<Todo::Task, 12> = []::<Todo::Task, 12>;
  let mut next_id: i64                  = 1;

  fn spawn() -> Unit {}

  fn add(title: String) -> Todo::Task or Todo::TaskErr {
    match items.len() < 12 {
      true  -> {
        let task = Todo::Task { id: next_id, title: title, done: false };
        items.append(task);
        mut next_id with (next_id + 1);
        task
      }
      false -> Todo::TaskErr::Full("the todo list holds at most 12 tasks")
    }
  }

  fn complete(id: i64) -> Unit or Todo::TaskErr {
    match items.filter((t: Todo::Task) => t.id == id).len() > 0 {
      true  -> {
        mut items with (items.map((t: Todo::Task) => match t.id == id {
          true  -> t with { done: true }
          false -> t
        }));
      }
      false -> Todo::TaskErr::NotFound(id, "no task with id " ++ Show::show(id))
    }
  }

  fn all() -> List<Todo::Task, 12> {
    items
  }

  test {}
}
