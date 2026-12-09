mod Main

record NoPath { to: Int }

fn known(id: Int) -> String = if id > 3 { "Grace" } else { "Ada" }

fn lookup(id: Int) -> String or NoPath = if id > 5 { NoPath { to: id } } else { known(id) }

fn shout(line: String) effect Console -> Unit = Console::line(line)

// refuses: E0863: 15, 5

// The chain could still answer NoPath, so the statement would drop it, as the call `lookup(id);` would.
fn welcome(id: Int) -> Unit {
    lookup(id) |> shout;
}

fn main() -> Int = 0
