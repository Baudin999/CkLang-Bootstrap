mod Main

fn main() -> Int {
   let mut n: Int = 0;
   while n < 10 {
      n with mut n + 1;
   }
   n
}
