mod Main

// The top left cell, and the cell at the top of the right column.
const start: Bfs::Cell = Cell { x: 0, y: 0 };
const goal: Bfs::Cell = Cell { x: 4, y: 0 };

// What main answers when no path joins the cells.
const no_path: Int = -1;

// From (0, 0) the path runs right to (2, 0), down to (2, 2), right to (4, 2) and up to the goal (4, 0): 2 + 2 + 2 + 2
// = 8 steps. main prints 8 and answers it.
fn main() effect Console -> Int {
    match Bfs::shortest(start, goal) {
    | Some(steps) => {
        Console::line(steps.show());
        steps
    }
    | None => {
        Console::line("no path");
        no_path
    }
    }
}
