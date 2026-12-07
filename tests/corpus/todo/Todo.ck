mod Todo

// The list holds at most eight tasks, and a title at most sixteen bytes.
const capacity: Int = 8;
const title_size: Int = 16;

type Title = String<title_size>

// What to add: the id and the title of a task, which starts open.
record Entry { id: Int, title: Title }

record Task { id: Int, title: Title, done: Bool }

// The slots of a list of tasks, which holds eight.
type Slots = List<Task, capacity>

newtype Tasks = Slots

trait Checklist<T> {
    fn add(tasks: T, entry: Entry) -> T
    fn complete(tasks: T, id: Int) -> T
    fn open_count(tasks: T) -> Int
}

// The task as it is once the task of id `id` is done: that one is done, any other is as it was.
fn finished(task: Task, id: Int) -> Task {
    if task.id == id {
        Task { id: task.id, title: task.title, done: true }
    } else {
        task
    }
}

impl Checklist<Tasks> {
    fn add(tasks: Tasks, entry: Entry) -> Tasks {
        let mut added: Slots = tasks::<Slots>;
        mut added with added ++ [Task { id: entry.id, title: entry.title, done: false }];
        added::<Tasks>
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
