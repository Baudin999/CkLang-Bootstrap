mod Main

record W { a: Int, b: Int }

fn main() -> Int {
   let mut w: W = W { a: 1, b: 40 };
   w.a with mut w.a + 1;
   w.a + w.b
}
