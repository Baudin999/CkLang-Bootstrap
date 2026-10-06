mod Main

// docs/03-types.md: an index lives below `len`, not below `size`. The book's
// fixture docs/examples/list_read_past_length_refuses binds `sum` without a
// type, which this compiler does not parse yet; this is the same program typed.
fn main() -> Int {
  let mut xs: List<Int, 4> = [40];
  xs[1] with mut 1;
  xs[1] with mut 2;
  let sum: Int = xs[0] + xs[1];
  sum + xs[2]
}
