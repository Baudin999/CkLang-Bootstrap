mod Todo

// The slots of a list of tasks.
type Slots = List<Task, size: capacity>

// The task as it is once the task of id `id` is done: that one is done, any other is as it was.
fn finished(task: Task, id: Int) -> Task {
    if task.id == id {
        Task { id: task.id, title: task.title, done: true }
    } else {
        task
    }
}

impl Checklist<Tasks> {
    fn add(tasks: Tasks, entry: Entry) -> Tasks or CollectionFull {
        let mut added: Slots = tasks::<Slots>;
        let mut answer: Tasks or CollectionFull = tasks;
        mut {
            match added.append([Task { id: entry.id, title: entry.title, done: false }]) {
            | Unit => answer = added::<Tasks>
            | full: CollectionFull => answer = full
            }
        }
        answer
    }

    fn complete(tasks: Tasks, id: Int) -> Tasks {
        let done: Slots = [for task in tasks::<Slots> => finished(task, id)];
        done::<Tasks>
    }

    fn open_count(tasks: Tasks) -> Int {
        let mut open: Int = 0;
        for task in tasks::<Slots> {
            if !task.done {
                mut open with open + 1;
            }
        }
        open
    }
}

// Two tasks are added and one completed, so one stays open.
test fn a_completed_task_is_no_longer_open() -> Unit {
    let mut tasks: Tasks = []::<Tasks>;
    match tasks.add(Entry { id: 1, title: "water plants" }) {
    | added: Tasks => mut tasks with added
    | CollectionFull => Assert::that(false)
    }
    match tasks.add(Entry { id: 2, title: "book flights" }) {
    | added: Tasks => mut tasks with added
    | CollectionFull => Assert::that(false)
    }
    mut tasks with tasks.complete(1);
    Assert::that(tasks.open_count() == 1)
}
