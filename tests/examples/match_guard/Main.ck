mod Main

fn grade(n: Int) -> Int =
   match n {
      0 -> 1,
      k when k > 10 -> 2,
      _ -> 3,
   }

fn main() -> Int = grade(11)
