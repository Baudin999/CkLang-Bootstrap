mod Main

type Small = u8
newtype Meters = Int

record Boxed { at: Int, tag: Small }

data Tree {
   Leaf,
   Node(Int),
}

fn widen(b: byte) -> Int = (b)::Int

fn main() -> Int {
   let b: Boxed = Boxed { at: 40, tag: (7)::u8 };
   widen((35)::byte) + (b.tag)::Int
}
