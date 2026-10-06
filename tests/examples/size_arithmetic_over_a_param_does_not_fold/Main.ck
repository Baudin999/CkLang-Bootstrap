mod Main

fn grow(a: List<Int>) -> List<Int, a.size + 1> {
   let out: List<Int, a.size + 1> = [];
   out
}

fn main() -> Int {
   let a: List<Int, 4> = [1, 2, 3, 4];
   let b = grow(a);
   (b.size)::Int
}
