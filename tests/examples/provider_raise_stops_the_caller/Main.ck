mod Main

fn boom(z: Int) -> Int = 1 / z

fn main() -> Int effect Guard {
  Guard::admit(1);
  boom(0)
}
