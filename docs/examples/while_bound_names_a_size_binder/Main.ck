mod Main

fn count_to<s: Size>(xs: List<Int, s>) -> Int {
   let mut i: Int = 0;
   while<s> i < 3 {
      i with mut i + 1;
   }
   i
}

fn main() -> Int {
   let xs: List<Int, 8> = [1, 2, 3];
   count_to(xs)
}
