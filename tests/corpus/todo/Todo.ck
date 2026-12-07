mod Todo

// The list holds at most eight tasks, and a title at most sixteen bytes.
const capacity: Int = 8;
const title_size: Int = 16;

record Task { id: Int, title: String<title_size>, done: Bool }

fn add(tasks: List<Task, capacity>, id: Int, title: String<title_size>) -> List<Task, capacity> {
    let mut added: List<Task, capacity> = tasks;
    mut added with added ++ [Task { id: id, title: title, done: false }];
    added
}

fn complete(tasks: List<Task, capacity>, id: Int) -> List<Task, capacity> =
    [for task in tasks => if task.id == id { Task { id: task.id, title: task.title, done: true } } else { task }]

fn open_count(tasks: List<Task, capacity>) -> Int {
    let mut open: Int = 0;
    for task in tasks {
        if !task.done {
            mut open with open + 1;
        }
    }
    open
}
