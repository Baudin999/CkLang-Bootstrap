mod Main

trait Pick<T> {
   fn pick(count: Size, xs: List<Int, count>, t: T) -> Int
}

record Box {
   v: Int,
}

impl Pick<Box> {
   fn pick(count: Size, xs: List<Int, count>, b: Box) -> Int = xs[0] + b.v
}

fn main() -> Int {
   let b = Box { v: 1 };
   let xs: List<Int, 4> = [41, 0, 0, 0];
   b.pick(4::Size, xs)
}
