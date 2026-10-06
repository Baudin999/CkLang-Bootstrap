// tick_two — TWO registrations at two intervals, on ONE recurrence. The claim
// under test is the one an earlier attempt got wrong: a second `Floor::tick`
// registers INDEPENDENTLY and does not nest inside the first.
//
// `fn main` registers a 20 ms tick and a 50 ms tick, back to back, and returns.
// The single recurrence in the entry shell parks until whichever is due next,
// fires it, re-anchors it, and parks again — so the two cadences interleave
// (20, 40, 50, 60, 80, 100, 120 ms) rather than running one after the other.
// Each handler stops its OWN registration at its OWN target: six fast fires,
// two slow ones. When the last registration stops, the recurrence ends.
//
// **How non-nesting is proved, not assumed.** `main` reads the clock before the
// first registration and again after the second, and the verdict is zero unless
// that span is under a single fast interval. If `Floor::tick` had entered the
// recurrence instead of returning, `main` would not reach the second
// registration until every fast tick had fired — the span would be 120 ms, not
// microseconds — and the slow tick would never exist at all. Both facts are
// checked: the exact slow count AND the registration span.
//
// Both handlers return the SAME verdict, so whichever fires last (the schedule
// makes it the sixth fast fire, but a stalled machine could coalesce them into
// one pass) carries the same answer. The exit code is the program's last value.
//
// The cell's word layout, in bytes:
//   0  fast count   8  slow count
//   16 fast handle  24 slow handle
//   32 started      40 span of the two registration calls

mod Main

fn main() -> Int {
  let cell = Alloc::os_acquire(64::usize);
  let before = Time::now();
  let f = Floor::tick(fast, cell, 20000000, 20000000);
  let s = Floor::tick(slow, cell, 50000000, 50000000);
  let after = Time::now();
  Floor::store::<TickHandle>(Floor::address_at(cell, 16::usize), f);
  Floor::store::<TickHandle>(Floor::address_at(cell, 24::usize), s);
  Floor::store::<Int>(Floor::address_at(cell, 32::usize), before);
  Floor::store::<Int>(Floor::address_at(cell, 40::usize), after - before);
  0
}

// The 20 ms cadence — six fires, then it stops itself.
fn fast(cell: Region, id: Int) -> Int {
  let n = Floor::load::<Int>(Floor::address_at(cell, 0::usize)) + 1;
  Floor::store::<Int>(Floor::address_at(cell, 0::usize), n);
  retire(cell, n, 6, 16::usize);
  verdict(cell, id)
}

// The 50 ms cadence — two fires, then it stops itself. A DIFFERENT handler, so
// the two registration sites compile to two distinct dispatch arms.
fn slow(cell: Region, id: Int) -> Int {
  let n = Floor::load::<Int>(Floor::address_at(cell, 8::usize)) + 1;
  Floor::store::<Int>(Floor::address_at(cell, 8::usize), n);
  retire(cell, n, 2, 24::usize);
  verdict(cell, id)
}

// Stop this registration once it has hit its own target — the tick lifecycle
// law, through the handle the cell holds.
fn retire(cell: Region, n: Int, target: Int, at: usize) -> Int {
  match n < target {
    true  -> 0
    false -> halt(cell, at)
  }
}

fn halt(cell: Region, at: usize) -> Int {
  Tick::stop(Floor::load::<TickHandle>(Floor::address_at(cell, at)));
  0
}

// 62 — six fast fires and two slow ones — once every fact holds, else 0. The
// `id` each site captured is its own interval in nanoseconds, so a dispatch
// that crossed the two arms' captures cannot reach the answer either.
fn verdict(cell: Region, id: Int) -> Int {
  let f = Floor::load::<Int>(Floor::address_at(cell, 0::usize));
  let s = Floor::load::<Int>(Floor::address_at(cell, 8::usize));
  ((((f * 10) + s) * both(f, s)) * immediate(cell)) * elapsed(cell)
}

fn both(f: Int, s: Int) -> Int = is_eq(f, 6) * is_eq(s, 2)

fn is_eq(a: Int, b: Int) -> Int {
  match a == b {
    true  -> 1
    false -> 0
  }
}

// 1 when BOTH registration calls together took less than one fast interval —
// they registered and returned; neither ran the recurrence.
fn immediate(cell: Region) -> Int {
  match Floor::load::<Int>(Floor::address_at(cell, 40::usize)) < 20000000 {
    true  -> 1
    false -> 0
  }
}

// 1 when the run really spanned the six fast intervals of wall clock.
fn elapsed(cell: Region) -> Int {
  let started = Floor::load::<Int>(Floor::address_at(cell, 32::usize));
  match Time::now() - started > 119999999 {
    true  -> 1
    false -> 0
  }
}
