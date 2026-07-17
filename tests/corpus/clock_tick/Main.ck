// clock_tick — the MA3b tick stone (snake.md Rung 2's shape, driven directly
// from `fn main` — no scheduler exists yet, MA3c builds it ON this): a
// registered 30 ms tick delivers FOUR ordinary messages through the
// `Mailbox.ck` ring, the CPU PARKED between ticks, and the tick count is the
// exit code.
//
//   1. install the mailbox + the clock, register "every 30 ms (30000000 ns),
//      enqueue 7" — and `defer Clock::deregister(clock, t)`: the tick
//      LIFECYCLE law (owner, 2026-07-03) — the registration is stopped in a
//      `defer`, both exits, no orphaned tick;
//   2. the drive loop (`while<64>`, bounded like everything): park via
//      `Time::sleep(Clock::next_due(clock, Time::now()))` — the kernel
//      sleeps until the next due instant, NOTHING SPINS — then `check_due`
//      (due ticks enqueue FIFO), then drain the mailbox counting only
//      genuine tick payloads (`m == 7` — corruption cannot count);
//   3. four ticks counted → exit 4. Four 30 ms periods put the run's
//      wall-clock at ≥ 120 ms — the gate's parked-not-spun proxy (plan row
//      14c): the ticks are REAL TIME, never delivered in one burst.
//
// Counters live in memory (no `let mut` — the while_bound precedent).
// Gated by `ck_driver/tests/clock_tick_run.rs` (exit 4 + freestanding +
// the wall-clock lower bound).

mod Main

fn main() -> Int {
  let mb = Mailbox::install(8, 8);
  let clock = Clock::install();
  let t = Clock::register(clock, 30000000, mb, 7);
  defer Clock::deregister(clock, t);
  let ticks = Alloc::os_acquire(64::<usize>);
  while<64> Floor::load::<Int>(Floor::handle_at(ticks, 0::<u64>)) < 4 {
    Time::sleep(Clock::next_due(clock, Time::now()));
    Clock::check_due(clock, Time::now());
    drain(mb, ticks);
  }
  Floor::load::<Int>(Floor::handle_at(ticks, 0::<u64>))
}

// Drain the mailbox FIFO (probe-then-take — the Mailbox.ck law), counting
// only genuine tick payloads: a corrupted or foreign word would leave the
// count short and the exit wrong.
fn drain(mb: Region, ticks: Region) -> Int {
  while<8> Mailbox::len(mb) > 0 {
    let m = Mailbox::dequeue(mb);
    let hit = is_tick(m);
    let n = Floor::load::<Int>(Floor::handle_at(ticks, 0::<u64>));
    Floor::store::<Int>(Floor::handle_at(ticks, 0::<u64>), n + hit);
  }
  0
}

// 1 for the registered tick payload, 0 for anything else.
fn is_tick(m: Int) -> Int {
  match m == 7 {
    true  -> 1
    false -> 0
  }
}
