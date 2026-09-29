mod Main

fn main() -> Int {
  let mut xs: List<Int, 4> = [40];
  xs[1] with mut 1;
  xs[1] with mut 2;
  xs[0] + xs[1]
}
