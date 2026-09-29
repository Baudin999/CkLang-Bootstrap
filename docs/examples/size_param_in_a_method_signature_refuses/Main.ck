mod Main

trait Pick {
  fn pick(count: Size, xs: List<Int, count>, self: Self) -> Int
}

record Box {
  v: Int,
}

impl Pick<Box> {
  fn pick(count: Size, xs: List<Int, count>, self: Box) -> Int = xs[0] + self.v
}

fn main() -> Int {
  let b = Box { v: 1 };
  let xs: List<Int, 4> = [41, 0, 0, 0];
  b.pick(4::Size, xs)
}
