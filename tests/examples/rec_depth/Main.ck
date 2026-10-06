mod Main

fn rec<8> down(n: Int) -> Int = if n == 0 { 0 } else { down(n - 1) }

fn main() -> Int {
   let mut n: Int = 0;
   while<16> n < 10 {
      n with mut n + 1;
   }
   n + down(3)
}
