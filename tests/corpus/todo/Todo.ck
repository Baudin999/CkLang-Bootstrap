mod Todo

record Task { id: Int, title: String<16>, done: Bool }

fn add(tasks: List<Task, 8>, id: Int, title: String<16>) -> List<Task, 8> {
    let mut added: List<Task, 8> = tasks;
    mut added with added ++ [Task { id: id, title: title, done: false }];
    added
}

fn complete(tasks: List<Task, 8>, id: Int) -> List<Task, 8> =
    [for task in tasks => if task.id == id { Task { id: task.id, title: task.title, done: true } } else { task }]

fn open_count(tasks: List<Task, 8>) -> Int {
    let mut open: Int = 0;
    for task in tasks {
        if !task.done {
            mut open with open + 1;
        }
    }
    open
}
