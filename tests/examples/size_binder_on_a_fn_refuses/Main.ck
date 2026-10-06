mod Main

fn total<n: Size>(xs: List<Int, n>) -> Int { xs[0] }

fn main() -> Int {
   let xs: List<Int, 3> = [42, 1, 2];
   total(xs)
}
