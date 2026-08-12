// Worker — counts, then stops itself. Its `despawn` runs from the generated
// `Actor::stop`, while the state is still live, and prints what it observed.

mod Worker

record Inc {}
record Done {}

actor Worker {

  let mut index: u8 = 0::u8;

  fn spawn() -> Unit effect Log {
    Log::info("worker spawned\n");
  }

  fn receive<Inc>(m: Inc) -> Unit {
    index with mut (index + 1::u8);
  }

  // The hard kill runs `despawn` first, so the line below still sees `index`.
  fn receive<Done>(m: Done) -> Unit {
    stop();
  }

  fn despawn() -> Unit effect Log {
    Log::info(("counted to: " ++ Show::show(index::u64)) ++ "\n");
  }
}
