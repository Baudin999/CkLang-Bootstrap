mod Main

data Maybe { Some(Int), None }

fn main() -> Int {
  match Maybe::Some(42) {
    Maybe::Some(x) -> x
    Maybe::None -> 0
  }
}
