mod Life

// The block around a cell is block cells across, its own cell in the middle.
const block: Int = 3;
const centre: Int = 1;

// A dead cell with birth live neighbours comes alive, and a live cell with survival or birth of them lives on.
const birth: Int = 3;
const survival: Int = 2;

// The slots of a grid: a filled slot is a live cell.
type Slots = List<Bool, size: cells>

fn index(x: Int, y: Int) -> Int = y * side + x

fn alive(grid: Grid, x: Int, y: Int) -> Bool {
    if (x < 0 || x >= side) || (y < 0 || y >= side) {
        false
    } else {
        match grid::<Slots>[index(x, y)] {
        | Some(live) => live
        | None => false
        }
    }
}

// The live cells among the eight around (x, y): the three rows above, level with and below it, by the three columns.
// A cell off the grid has none counted.
fn neighbours(grid: Grid, x: Int, y: Int) -> Int {
    let mut count: Int = 0;
    if (x >= 0 && x < side) && (y >= 0 && y < side) {
        for row in block {
            for column in block {
                if (row != centre || column != centre) && alive(grid, x + column - centre, y + row - centre) {
                    mut count with count + 1;
                }
            }
        }
    }
    count
}

impl Evolve<Grid> {
    fn place(grid: Grid, cell: Cell) -> Grid {
        let mut placed: Slots = grid::<Slots>;
        mut placed[index(cell.x, cell.y)] with true;
        placed::<Grid>
    }

    fn next(grid: Grid) -> Grid {
        let mut world: Slots = [];
        for y in side {
            for x in side {
                let around: Int = neighbours(grid, x, y);
                if around == birth || (alive(grid, x, y) && around == survival) {
                    mut world[index(x, y)] with true;
                }
            }
        }
        world::<Grid>
    }

    fn live_count(grid: Grid) -> Int {
        let mut count: Int = 0;
        for filled in grid::<Slots> {
            mut count with count + 1;
        }
        count
    }
}

// A blinker: three live cells in a row turn into three in a column about the same middle cell. The middle has two
// live neighbours and lives on, each end has one and dies, and the cells above and below the middle have three and
// come alive.
test fn a_blinker_turns_from_a_row_into_a_column() -> Unit {
    let mut grid: Grid = []::<Grid>;
    mut grid with grid.place(Cell { x: 1, y: 2 });
    mut grid with grid.place(Cell { x: 2, y: 2 });
    mut grid with grid.place(Cell { x: 3, y: 2 });
    let turned: Grid = grid.next();
    Assert::that(turned.live_count() == 3);
    Assert::that(alive(turned, 2, 1));
    Assert::that(alive(turned, 2, 2));
    Assert::that(alive(turned, 2, 3))
}
