mod Life

// A filled slot is a live cell. The grid is 8 by 8, row by row, and the world ends at its edge: past it every cell is
// dead.

fn alive(grid: List<Bool, 64>, x: Int, y: Int) -> Bool {
    if (x < 0 || x >= 8) || (y < 0 || y >= 8) {
        false
    } else {
        match grid[y * 8 + x] {
        | Some(live) => live
        | None => false
        }
    }
}

// The live cells among the eight around (x, y): the three rows above, level with and below it, by the three columns.
// A cell off the grid has none counted.
fn neighbours(grid: List<Bool, 64>, x: Int, y: Int) -> Int {
    let mut count: Int = 0;
    if (x >= 0 && x < 8) && (y >= 0 && y < 8) {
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

fn place(grid: List<Bool, 64>, x: Int, y: Int) -> List<Bool, 64> {
    let mut placed: List<Bool, 64> = grid;
    mut placed[y * 8 + x] with true;
    placed
}

fn next(grid: List<Bool, 64>) -> List<Bool, 64> {
    let mut world: List<Bool, 64> = [];
    for y in 8 {
        for x in 8 {
            let around: Int = neighbours(grid, x, y);
            if around == 3 || (alive(grid, x, y) && around == 2) {
                mut world[y * 8 + x] with true;
            }
        }
    }
    world
}

fn live_count(grid: List<Bool, 64>) -> Int {
    let mut count: Int = 0;
    for cell in grid {
        mut count with count + 1;
    }
    count
}
