mod Main

fn main() -> Int {
  let xs: List<Int, 8> = [1, 2, 3];
  match Collection::len(xs) == 3::usize {
    true -> 42,
    false -> 7
  }
}
