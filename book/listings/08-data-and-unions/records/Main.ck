mod Main

// ANCHOR: types
// A point on a grid of whole numbers.
record Point { x: Int, y: Int }

// A person: an age and where they live. A field may hold another record.
record Person { age: Int, home: Point }
// ANCHOR_END: types

// ANCHOR: main
// The update writes age and home where p lies and leaves nothing else: p's age is 31 and its home (4, 5).
// 31 + 4 + 5 is 40.
// returns: 40
fn main() -> Int {
    let mut p: Person = Person { age: 30, home: Point { x: 1, y: 2 } };
    mut p with { age: 31, home: Point { x: 4, y: 5 } };
    p.age + p.home.x + p.home.y
}
// ANCHOR_END: main

// ANCHOR: test
// A literal writes every field, and an update the fields it names: here only x, so y keeps its 2.
test fn an_update_keeps_the_fields_it_does_not_name() -> Unit {
    let mut q: Point = Point { x: 1, y: 2 };
    mut q with { x: 9 };
    Assert::that(q.x == 9);
    Assert::that(q.y == 2)
}
// ANCHOR_END: test
