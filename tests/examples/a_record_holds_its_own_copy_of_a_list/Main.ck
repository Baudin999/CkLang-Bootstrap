mod Main

record G { xs: List<Int, 4> }

fn main() -> Int {
  let ys: List<Int, 4> = [1, 2];
  let mut g = G { xs: ys };
  let zs = g.xs;
  g.xs[0] with mut 40;
  (ys[0] + zs[0]) + 40
}
