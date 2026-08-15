// exit: 64
mod Main

const EXIT_CODE: u8 = 42;

fn sum(x:Int, y:Int) -> Int { x + y }

fn main() -> Int {
  let n = sum(10, 12);
  n + (EXIT_CODE)::Int
}
