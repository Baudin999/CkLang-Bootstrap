// defer_runs — the LC10 `defer` stone: defers run at the NORMAL scope exit,
// after the body, in REVERSE registration order.
//
// `work` stores 1, then exits through its two defers. Reverse order runs the
// later-registered defer first: (1 + 20) * 2 = 42 — the exit code. Running
// them in registration order would produce (1 * 2) + 20 = 22, and not running
// them at all would produce 1, so 42 proves both halves of the contract.
// Freestanding: the cell is one mmap'd word (`Memory` floor, FS4/FS5). The
// arithmetic rides two tiny user fns so each store argument carries a
// manifest `Int` (the deferred store's turbofish pin stays uncontested).

mod Main

fn twice(v: Int) -> Int {
  v * 2
}

fn plus_twenty(v: Int) -> Int {
  v + 20
}

fn work(r: Region) -> Unit {
  defer Memory::store::<Int>(Memory::handle_at::<Int>(r, 0), twice(Memory::load::<Int>(Memory::handle_at::<Int>(r, 0))));
  defer Memory::store::<Int>(Memory::handle_at::<Int>(r, 0), plus_twenty(Memory::load::<Int>(Memory::handle_at::<Int>(r, 0))));
  Memory::store::<Int>(Memory::handle_at::<Int>(r, 0), 1);
}

fn run(r: Region) -> Int {
  work(r);
  Memory::load::<Int>(Memory::handle_at::<Int>(r, 0))
}

fn main() -> Int {
  run(Memory::os_acquire(64))
}
