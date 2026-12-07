mod Main

// The R-pentomino, five live cells.
const r_pentomino: List<Life::Cell, 5> = [
    Cell { x: 4, y: 3 },
    Cell { x: 5, y: 3 },
    Cell { x: 3, y: 4 },
    Cell { x: 4, y: 4 },
    Cell { x: 4, y: 5 }
];

const generations: Int = 4;

// The R-pentomino grows through 6, 7 and 9 live cells to 8 live cells at the fourth generation.
// returns: 8
fn main() -> Int {
    let mut grid: Life::Grid = []::<Life::Grid>;
    for cell in r_pentomino {
        mut grid with grid.place(cell);
    }
    for generation in generations {
        mut grid with grid.next();
    }
    grid.live_count()
}
