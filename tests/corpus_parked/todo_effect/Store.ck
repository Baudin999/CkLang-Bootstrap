// Store — the `TaskStore` capability: the seam the app is written against. The
// contract is rowless (the capability IS the effect); the bundled `test {}` is
// the in-memory mock every test resolves to automatically.

mod Store

effect TaskStore {

  /// <summary>Add a task; the store assigns its id.</summary>
  fn add(title: String) -> Todo::Task or Todo::TaskErr

  /// <summary>Mark the task with this id done.</summary>
  fn complete(id: i64) -> Unit or Todo::TaskErr

  /// <summary>Every task, in insertion order. In-memory, so it cannot fail.</summary>
  fn all() -> List<Todo::Task, 12>

  test {
    state {
      items:   List<Todo::Task, 12> = [],
      next_id: i64                  = 1,
    }

    fn add(title: String) -> Todo::Task or Todo::TaskErr {
      match items.len() < 12 {
        true  -> {
          let task = Todo::Task { id: next_id, title: title, done: false };
          items.append(task);
          next_id with mut (next_id + 1);
          task
        }
        false -> Todo::TaskErr::Full("the todo list holds at most 12 tasks")
      }
    }

    fn complete(id: i64) -> Unit or Todo::TaskErr {
      match items.filter((t: Todo::Task) => t.id == id).len() > 0 {
        true  -> {
          items with mut (items.map((t: Todo::Task) => match t.id == id {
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
  }
}
