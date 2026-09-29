mod Main

const K: Int = 4;

fn main() -> Int {
  let xs: List<Int, 4> = [10, 11, 12, 9];
  let below = xs[0 - 1];
  let past = xs[K];
  let last = xs[K - 1];
  (below + past) + last
}
