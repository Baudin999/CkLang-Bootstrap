mod Main

fn main() -> Int {
  let mut xs: List<Int, 2> = [40, 2];
  let mut i: Int = 2;
  xs[i] with mut 7;
  xs[0] + xs[1]
}
