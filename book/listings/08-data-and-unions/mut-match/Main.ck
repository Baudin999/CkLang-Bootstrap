mod Main

record Person { age: Int, height: Int }

// ANCHOR: main
// The first `mut match` binds the filled slot 1 where it lies: p is that Person, and the write lands in the list. Slot 2
// is empty, so the second takes its `None` arm, which fills it. The ages are 10, 21 and 7: 38.
// returns: 38
fn main() -> Int {
    let mut people: List<Person, 3> = [Person { age: 10, height: 140 }, Person { age: 20, height: 170 }];
    mut match people[1] {
    | Some(p) => { p.age = 21; }
    | None => { }
    }
    mut match people[2] {
    | Some(p) => { p.age = 0; }
    | None => { people[2] = Person { age: 7, height: 120 }; }
    }
    let mut total: Int = 0;
    for p in people {
        mut total with total + p.age;
    }
    total
}
// ANCHOR_END: main
