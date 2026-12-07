mod Life

// A filled slot is a live cell. The grid is 8 by 8, row by row, and the world ends at its edge: past it every cell is dead.

fn alive(grid: List<Bool, 64>, x: Int, y: Int) -> Int {
    if (x < 0 || x >= 8) || (y < 0 || y >= 8) {
        0
    } else {
        match grid[y * 8 + x] {
        | Some(live) => 1
        | None => 0
        }
    }
}

fn neighbours(grid: List<Bool, 64>, x: Int, y: Int) -> Int {
    let above: Int = (alive(grid, x - 1, y - 1) + alive(grid, x, y - 1)) + alive(grid, x + 1, y - 1);
    let beside: Int = alive(grid, x - 1, y) + alive(grid, x + 1, y);
    let below: Int = (alive(grid, x - 1, y + 1) + alive(grid, x, y + 1)) + alive(grid, x + 1, y + 1);
    (above + beside) + below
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
            let lives: Bool = alive(grid, x, y) == 1;
            if around == 3 || (lives && around == 2) {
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
