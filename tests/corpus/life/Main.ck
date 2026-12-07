mod Main

// The R-pentomino, five live cells, grows through 6, 7 and 9 live cells to 8 live cells at the fourth generation.
// returns: 8
fn main() -> Int {
    let mut grid: List<Bool, Life::cells> = [];
    mut grid with Life::place(grid, 4, 3);
    mut grid with Life::place(grid, 5, 3);
    mut grid with Life::place(grid, 3, 4);
    mut grid with Life::place(grid, 4, 4);
    mut grid with Life::place(grid, 4, 5);
    for generation in 4 {
        mut grid with Life::next(grid);
    }
    Life::live_count(grid)
}
