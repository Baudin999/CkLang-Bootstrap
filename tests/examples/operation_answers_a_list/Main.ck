mod Main

fn main() -> Int effect Quad {
  let xs = Quad::four();
  (xs[2])::Int * 10 + (xs[3])::Int
}
