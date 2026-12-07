mod Life

// A filled slot is a live cell. The grid is side by side cells, row by row, and the world ends at its edge: past it
// every cell is dead.
const side: Int = 8;
const cells: Int = side * side;

fn alive(grid: List<Bool, cells>, x: Int, y: Int) -> Bool {
    if (x < 0 || x >= side) || (y < 0 || y >= side) {
        false
    } else {
        match grid[y * side + x] {
        | Some(live) => live
        | None => false
        }
    }
}

// The live cells among the eight around (x, y): the three rows above, level with and below it, by the three columns.
// A cell off the grid has none counted.
fn neighbours(grid: List<Bool, cells>, x: Int, y: Int) -> Int {
    let mut count: Int = 0;
    if (x >= 0 && x < side) && (y >= 0 && y < side) {
        for row in 3 {
            for column in 3 {
                if (row != 1 || column != 1) && alive(grid, (x + column) - 1, (y + row) - 1) {
                    mut count with count + 1;
                }
            }
        }
    }
    count
}

fn place(grid: List<Bool, cells>, x: Int, y: Int) -> List<Bool, cells> {
    let mut placed: List<Bool, cells> = grid;
    mut placed[y * side + x] with true;
    placed
}

fn next(grid: List<Bool, cells>) -> List<Bool, cells> {
    let mut world: List<Bool, cells> = [];
    for y in side {
        for x in side {
            let around: Int = neighbours(grid, x, y);
            if around == 3 || (alive(grid, x, y) && around == 2) {
                mut world[y * side + x] with true;
            }
        }
    }
    world
}

fn live_count(grid: List<Bool, cells>) -> Int {
    let mut count: Int = 0;
    for cell in grid {
        mut count with count + 1;
    }
    count
}
