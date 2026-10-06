mod Main

fn main() -> Int {
   let mut squares: List<Int, 4> = [0, 0, 0, 0];
   let mut i: Int = 0;
   while<4> i < 4 {
      squares[i] with mut i * i;
      i with mut i + 1;
   }
   squares[3]
}
