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
  defer Floor::store::<Int>(Floor::handle_at(r, 0::<u64>), twice(Floor::load::<Int>(Floor::handle_at(r, 0::<u64>))));
  defer Floor::store::<Int>(Floor::handle_at(r, 0::<u64>), plus_twenty(Floor::load::<Int>(Floor::handle_at(r, 0::<u64>))));
  Floor::store::<Int>(Floor::handle_at(r, 0::<u64>), 1);
}

fn run(r: Region) -> Int {
  work(r);
  Floor::load::<Int>(Floor::handle_at(r, 0::<u64>))
}

fn main() -> Int {
  run(Alloc::os_acquire(64::<usize>))
}
