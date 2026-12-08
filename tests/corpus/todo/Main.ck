mod Main

// The four tasks to add, and the ids of the two to complete.
const plan: List<Todo::Entry, 4> = [
    Entry { id: 1, title: "write report" },
    Entry { id: 2, title: "water plants" },
    Entry { id: 3, title: "call the bank" },
    Entry { id: 4, title: "book flights" }
];

const finished: List<Int, 2> = [2, 4];

// Four tasks are added and two completed, so two stay open.
// returns: 2
fn main() -> Int {
    let mut tasks: Todo::Tasks = []::<Todo::Tasks>;
    for entry in plan {
        match tasks.add(entry) {
        | added: Todo::Tasks => mut tasks with added
        | CollectionFull => {}
        }
    }
    for id in finished {
        mut tasks with tasks.complete(id);
    }
    tasks.open_count()
}
