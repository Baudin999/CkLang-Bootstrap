mod Main

fn count_to(xs: List<Int, 8>) -> Int {
   let mut i: Int = 0;
   while<xs.size> i < 3 {
      i with mut i + 1;
   }
   i
}

fn main() -> Int {
   let xs: List<Int, 8> = [1, 2, 3];
   count_to(xs)
}
