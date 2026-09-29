mod Main

trait Firsts<C, T> {
   fn second(c: C) -> T
}

impl<T> Firsts<List<T, n>, T> {
   fn second(c: List<T, n>) -> T = c[1]
}

fn main() -> Int {
   let bs: List<byte, 4> = [7, 30, 9, 9];
   let xs: List<Int, 8> = [1, 4, 5];
   (Firsts::second(bs))::Int + Firsts::second(xs) * 3
}
