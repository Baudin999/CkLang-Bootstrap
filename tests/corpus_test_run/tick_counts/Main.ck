// tick_counts — the T12 gate for the ONE sanctioned non-1:1 grain,
// `Floor::tick` (`plan_intrinsics.md` §2a). `fn main` registers a 30 ms tick
// and RETURNS; the recurrence in the entry shell fires the handler four times,
// the handler stops its own registration at four, and the exit code is 4.
//
// Three things this proves, each wired into the exit code so a broken one
// cannot pass:
//
//   1. THE HANDLER ACTUALLY RAN N TIMES — the count lives in the region the
//      handler is handed as its capture, and the final fire returns it. A
//      handler that never ran leaves `fn main`'s own `0` as the exit code.
//   2. THE REGISTRATION RETURNED IMMEDIATELY, rather than looping inside
//      `Floor::tick`. `main` reads the clock either side of the call and
//      stores the span; the handler multiplies its answer by `immediate`,
//      which is 0 unless that span is under a single interval. If `tick`
//      blocked for its four periods, `main` would not reach the second
//      `Time::now()` until after the ticks, and the span would exceed it.
//   3. THE TICKS ARE REAL TIME, not a burst. The final fire checks that the
//      whole run spans at least four intervals of wall clock. A drive that
//      delivered four fires back-to-back finishes in microseconds and lands
//      far below that bound, zeroing the exit code.
//
// The exit code is the program's LAST VALUE: `fn main`'s tail seeds it and
// each handler return supersedes it as it fires (`Floor.ck`, the `tick` block).
// That is why `main` can return 0 and the program still exits 4.
//
// The cell's word layout, in bytes:
//   0  count       — fires so far
//   8  handle      — the `TickHandle`, so the handler can stop itself
//   16 registered  — `Time::now()` immediately BEFORE the registration
//   24 span        — how long the registration call itself took

mod Main

fn main() -> Int {
  let cell = Alloc::os_acquire(64::usize);
  let before = Time::now();
  let h = Floor::tick(beat, cell, 7, 30000000);
  let after = Time::now();
  Floor::store::<TickHandle>(Floor::address_at(cell, 8::usize), h);
  Floor::store::<Int>(Floor::address_at(cell, 16::usize), before);
  Floor::store::<Int>(Floor::address_at(cell, 24::usize), after - before);
  0
}

// One fire: bump the count, then answer. The `id` the registration captured
// rides in as an ordinary argument — the closure destructured into data — so a
// dispatch that lost it cannot pass either.
fn beat(cell: Region, id: Int) -> Int {
  let n = Floor::load::<Int>(Floor::address_at(cell, 0::usize)) + 1;
  Floor::store::<Int>(Floor::address_at(cell, 0::usize), n);
  answer(cell, n, id)
}

// Below the target the answer is the running count (superseded by the next
// fire); at the target the registration stops and the verdict is final.
fn answer(cell: Region, n: Int, id: Int) -> Int {
  match n < 4 {
    true  -> n
    false -> settle(cell, n, id)
  }
}

// The tick lifecycle law: the registration is stopped through its handle —
// ordinary CkLang over `Floor::store`, no second floor grain.
fn settle(cell: Region, n: Int, id: Int) -> Int {
  Tick::stop(Floor::load::<TickHandle>(Floor::address_at(cell, 8::usize)));
  ((n * immediate(cell)) * elapsed(cell, n)) * tagged(id)
}

// 1 when `Floor::tick` returned inside a single interval — i.e. it registered
// and came back rather than running the recurrence itself.
fn immediate(cell: Region) -> Int {
  match Floor::load::<Int>(Floor::address_at(cell, 24::usize)) < 30000000 {
    true  -> 1
    false -> 0
  }
}

// 1 when `n` fires really took `n` intervals of wall clock — the parked, not
// burst, proof, measured against the same `CLOCK_REALTIME` the drive reads.
fn elapsed(cell: Region, n: Int) -> Int {
  let started = Floor::load::<Int>(Floor::address_at(cell, 16::usize));
  match Time::now() - started > n * 30000000 - 1 {
    true  -> 1
    false -> 0
  }
}

// 1 when the captured `id` arrived intact.
fn tagged(id: Int) -> Int {
  match id == 7 {
    true  -> 1
    false -> 0
  }
}
