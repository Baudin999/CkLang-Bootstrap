mod Main

// ANCHOR: steps
fn name_of(id: Int) -> String = if id > 5 { "Grace" } else { "Ada" }

fn shout(line: String) effect Console -> Unit = Console::line(line)
// ANCHOR_END: steps

// ANCHOR: welcome
// The chain answers Unit, so it stands as a statement, as the call `shout(name_of(id));` does. Only shout calls a
// Console operation, so only shout names Console: welcome names no effect.
fn welcome(id: Int) -> Unit {
    id |> name_of |> shout;
}
// ANCHOR_END: welcome

// ANCHOR: all
// A block that answers no value, such as a loop's body, needs no `;` after its last pipe.
fn welcome_all() -> Unit {
    for id in [1, 6] {
        id |> name_of |> shout
    }
}
// ANCHOR_END: all

// ANCHOR: main
// prints: Ada
// prints: Ada
// prints: Grace
// returns: 0
fn main() -> Int {
    welcome(1);
    welcome_all();
    0
}
// ANCHOR_END: main
