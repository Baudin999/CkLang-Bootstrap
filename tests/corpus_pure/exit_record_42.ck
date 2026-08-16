// exit: 42
mod Main

record Point { x: Int, y: Int }

fn main() -> Int {
   let p = Point { x: 40, y: 2 };
   p.x + p.y
}
