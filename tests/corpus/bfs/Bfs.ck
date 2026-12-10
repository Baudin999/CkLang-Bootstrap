mod Bfs

// A cell in the queue, with the steps it took to reach it.
record Step { cell: Cell, steps: Int }

// The four moves, as the change of column and the change of row: up, down, left, right.
const moves: Int = 4;
const across: List<Int, size: moves> = [0, 0, -1, 1];
const down: List<Int, size: moves> = [-1, 1, 0, 0];

// The byte of an open cell.
const open: byte = 46;

type Seen = List<Bool, size: cells>
type Frontier = Ring<Step, size: cells>

// The change one move makes: the move's slot of the list, or 0 when the slot is empty.
fn shift(changes: List<Int, size: moves>, move: Int) -> Int {
    match changes[move] {
    | Some(change) => change
    | None => 0
    }
}

// The place of a cell in the maze and in the seen list, or None when the cell lies outside the maze.
fn slot(cell: Cell) -> Option<Int> {
    let x: Int = cell.x;
    let y: Int = cell.y;
    if (x >= 0 && x < side) && (y >= 0 && y < side) {
        Some(y * side + x)
    } else {
        None
    }
}

fn is_open(cell: Cell) -> Bool {
    match slot(cell) {
    | Some(at) => {
        match maze[at] {
        | Some(b) => b == open
        | None => false
        }
    }
    | None => false
    }
}

fn is_seen(seen: Seen, cell: Cell) -> Bool {
    match slot(cell) {
    | Some(at) => {
        match seen[at] {
        | Some(done) => done
        | None => false
        }
    }
    | None => false
    }
}

// Marks the cell seen and queues it. Each cell is queued once, so the queue, which has a slot for every cell, is
// never full.
fn enter(mut queue: Frontier, mut seen: Seen, cell: Cell, steps: Int) -> Unit {
    match slot(cell) {
    | Some(at) => mut seen[at] with true
    | None => {}
    }
    match queue.write(Step { cell: cell, steps: steps }) {
    | Unit => {}
    | RingFull => {}
    }
}

fn shortest(from: Cell, to: Cell) -> Option<Int> {
    let mut found: Option<Int> = None;
    let mut searching: Bool = is_open(from) && is_open(to);
    let mut queue: Frontier = Ring { slots: [], write: 0, read: 0 };
    let mut seen: Seen = [];
    if searching {
        enter(queue, seen, from, 0);
    }
    // Each pass takes one cell off the queue, and no cell is queued twice, so cells passes empty it.
    while<cells> searching {
        match queue.read() {
        | None => { mut searching with false; }
        | Some(step) => {
            if step.cell.x == to.x && step.cell.y == to.y {
                mut found with Some(step.steps);
                mut searching with false;
            } else {
                // A coordinate or a step count at the edge of an Int stays there. The edge lies outside the maze, so a
                // cell clamped to it is no open cell, and no path of a 25-cell maze is that long.
                for move in moves {
                    let column: Int = Int::clamp(step.cell.x + shift(across, move));
                    let row: Int = Int::clamp(step.cell.y + shift(down, move));
                    let next: Cell = Cell { x: column, y: row };
                    if is_open(next) && !is_seen(seen, next) {
                        enter(queue, seen, next, Int::clamp(step.steps + 1));
                    }
                }
            }
        }
        }
    }
    found
}

// The cell at column x of row y.
fn cell_at(x: Int, y: Int) -> Cell = Cell { x: x, y: y }

// From (0, 0) the path runs right to (2, 0), down to (2, 2), right to (4, 2) and up to (4, 0): 2 + 2 + 2 + 2 steps.
test fn a_reachable_goal_is_the_fewest_steps_away() -> Unit {
    match shortest(cell_at(0, 0), cell_at(4, 0)) {
    | Some(steps) => Assert::that(steps == 8)
    | None => Assert::that(false)
    }
    match shortest(cell_at(0, 0), cell_at(2, 2)) {
    | Some(steps) => Assert::that(steps == 4)
    | None => Assert::that(false)
    }
}

// The row of walls splits the maze: the bottom row is open, and no path leads into it or out of it.
test fn a_goal_walled_off_has_no_path() -> Unit {
    match shortest(cell_at(0, 0), cell_at(0, 4)) {
    | Some(steps) => Assert::that(false)
    | None => {}
    }
    match shortest(cell_at(0, 4), cell_at(4, 0)) {
    | Some(steps) => Assert::that(false)
    | None => {}
    }
}

test fn a_start_equal_to_the_goal_is_0_steps_away() -> Unit {
    match shortest(cell_at(2, 1), cell_at(2, 1)) {
    | Some(steps) => Assert::that(steps == 0)
    | None => Assert::that(false)
    }
}

// The cell (3, 0) is a wall, and (0, 5) and (-1, 0) lie outside the maze.
test fn a_wall_or_a_cell_outside_the_maze_joins_no_cell() -> Unit {
    match shortest(cell_at(3, 0), cell_at(4, 0)) {
    | Some(steps) => Assert::that(false)
    | None => {}
    }
    match shortest(cell_at(0, 0), cell_at(0, 5)) {
    | Some(steps) => Assert::that(false)
    | None => {}
    }
    match shortest(cell_at(-1, 0), cell_at(4, 0)) {
    | Some(steps) => Assert::that(false)
    | None => {}
    }
}
