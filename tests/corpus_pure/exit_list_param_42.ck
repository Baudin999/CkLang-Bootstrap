// exit: 42
mod Main

fn head2(xs: List<Int, 4>) -> Int { xs[0] + xs[1] }

fn main() -> Int {
   let xs: List<Int, 4> = [40, 2, 0, 0];
   head2(xs)
}
