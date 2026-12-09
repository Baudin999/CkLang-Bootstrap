mod Main

record NoPath { to: Int }

fn lookup(id: Int) -> Int or NoPath = if id > 5 { NoPath { to: id } } else { id }

fn note(n: Int) effect Console -> Unit = Console::line("noted")

// refuses: E0863: 13, 5

// The chain could still answer NoPath, so the statement would drop it, as the call `lookup(id);` would.
fn welcome(id: Int) effect Console -> Unit {
    lookup(id) |> note;
}

fn main() -> Int = 0
