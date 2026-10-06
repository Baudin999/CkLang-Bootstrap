mod Main

fn cap(xs: List<Int>) -> Size = xs.size

fn main() -> Int {
   let a: List<Int, 8> = [1, 2, 3];
   let b: List<Int, 32> = [];
   (cap(a) + cap(b))::Int
}
