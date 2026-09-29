mod Main

fn first(count: Size, xs: List<Int, count>) -> Int { xs[0] }

fn pick(n: Int) -> Int {
   let xs: List<Int, 4> = [7, 8, 9, 10];
   first((n)::Size, xs)
}

fn main() -> Int = pick(4)
