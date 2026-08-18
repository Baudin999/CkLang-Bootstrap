mod Main

record Boxed { tag: u8 }

fn main() -> Int {
   let b: Boxed = Boxed { tag: 7 };
   (b.tag)::Int
}
