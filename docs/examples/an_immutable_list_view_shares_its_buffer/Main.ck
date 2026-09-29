mod Main

fn main() -> Int {
  let xs: List<Int, 8> = [1, 2, 3, 4];
  let t = Sliceable::tail(xs);
  match t.value.position == xs.value.position + 8::usize {
    true -> 42,
    false -> 7
  }
}
