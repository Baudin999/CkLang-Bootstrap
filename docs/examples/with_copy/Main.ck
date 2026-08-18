mod Main

record W { a: Int, b: Int }

fn main() -> Int {
   let w: W = W { a: 1, b: 40 };
   let v = w with { a: 2 };
   v.a + v.b
}
