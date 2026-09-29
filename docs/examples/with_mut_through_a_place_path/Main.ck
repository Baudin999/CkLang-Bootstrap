mod Main

record Address { street: Int }
record Person { home: Address, scores: List<Int, 4> }

fn main() -> Int {
  let mut p = Person { home: Address { street: 1 }, scores: [10]::List<Int, 4> };
  p.home.street with mut 20;
  p.scores[1] with mut 10;
  let mut grid: List<List<Int, 2>, 2> = [[1], [1]];
  grid[1][1] with mut 1;
  (p.home.street + (p.scores[0] + p.scores[1])) + (grid[1][0] + grid[1][1])
}
