mod Main

record Point { x: Int, y: Int }

fn sign(n: Int) -> Int {
   if n < 0 { 0 - 1 } else { 1 }
}

fn main() -> Int {
   let p = Point { x: 40, y: 2 };
   p.x + p.y * sign(5)
}
