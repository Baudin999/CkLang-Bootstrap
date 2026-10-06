mod Main

fn main() -> Int effect Source {
  let small = Source::take(4::Size);
  let large = Source::take(8::Size);
  (small.size)::Int + (large.size)::Int
}
