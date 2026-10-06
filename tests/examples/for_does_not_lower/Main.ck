mod Main

fn total(xs: List<Int, 4>, count: Int) -> Int {
   let mut sum: Int = 0;
   for i in 0..count {
      sum with mut sum + xs[i];
   }
   sum
}

fn main() -> Int {
   let xs: List<Int, 4> = [1, 2, 3, 4];
   total(xs, 4)
}
