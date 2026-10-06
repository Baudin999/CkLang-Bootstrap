mod Main

fn clamp(n: Int) -> Int {
   if n > 100 { return 100; }
   n
}

fn main() -> Int { clamp(250) }
