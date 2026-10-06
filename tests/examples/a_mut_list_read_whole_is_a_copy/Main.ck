mod Main

fn main() -> Int {
  let mut xs: List<Int, 4> = [1, 2];
  let ys = xs;
  xs[0] with mut 40;
  ys[0] + 41
}
