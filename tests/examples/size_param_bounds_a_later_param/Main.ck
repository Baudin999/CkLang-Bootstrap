mod Main

fn first(count: Size, xs: List<Int, count>) -> Int { xs[0] }

fn main() -> Int {
   let xs: List<Int, 4> = [7, 8, 9, 10];
   first(4::Size, xs)
}
