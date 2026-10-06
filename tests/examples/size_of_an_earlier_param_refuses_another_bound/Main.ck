mod Main

fn dot(a: List<Int>, b: List<Int, a.size>) -> Int { a[0] * b[0] }

fn main() -> Int {
   let a: List<Int, 4> = [1, 2, 3, 4];
   let b: List<Int, 8> = [1, 2, 3, 4];
   dot(a, b)
}
