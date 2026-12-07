mod Main

// Four tasks are added and two completed, so two stay open.
// returns: 2
fn main() -> Int {
    let mut tasks: List<Task, Todo::capacity> = [];
    mut tasks with Todo::add(tasks, 1, "write report");
    mut tasks with Todo::add(tasks, 2, "water plants");
    mut tasks with Todo::add(tasks, 3, "call the bank");
    mut tasks with Todo::add(tasks, 4, "book flights");
    mut tasks with Todo::complete(tasks, 2);
    mut tasks with Todo::complete(tasks, 4);
    Todo::open_count(tasks)
}
