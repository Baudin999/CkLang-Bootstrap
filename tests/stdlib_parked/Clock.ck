// Clock — impl: the timer queue in PURE CkLang (MA3b, plan row 14c's second
// checkpoint). Public surface + prose in Clock.ckh. Every line here is CkLang
// over the existing floor — `Memory` word ops over one acquired region,
// `Time::now`/the `Sys` time pair (MA3b's two leaves), and `Mailbox::enqueue`
// for delivery. A DUE tick enqueues an ORDINARY message (FIFO, the normal
// mailbox path — no special delivery, so determinism and the meta stream are
// untouched; decisions-scheduler-model.md §"Loops, Clock::tick, and the
// park").
//
// ALL TIMES ARE NANOSECONDS (the Time.ck unit decision — the wire envelope
// is ns, and integer division does not lower, so there is exactly one unit).
//
// DETERMINISM / TIE-BREAK: `check_due` walks entries in INDEX order — i.e.
// REGISTRATION order — so several ticks due at the same instant enqueue in
// the order they were registered, deterministically. Catch-up policy
// (LOCKED, owner 2026-07-05 — decisions-scheduler-model.md §"Multi-period
// catch-up"): one `check_due` fires each due entry AT MOST ONCE and
// RE-ANCHORS it — `next_due = now + interval`, using check_due's `now`
// PARAMETER (never a fresh clock read: determinism within the pass) — so a
// caller stalled past several intervals gets ONE late fire and a clean
// cadence after; missed periods are skipped, never delivered as a burst.
//
// TICK LIFECYCLE (owner, 2026-07-03 — recorded in
// decisions-scheduler-model.md): a registration is stopped in a `defer` —
// `let t = Clock::register(…); defer Clock::deregister(clock, t);` — the
// Supervisor.ck teardown precedent, so BOTH exits (normal + crash)
// deregister and no orphaned tick outlives its actor. tick→defer is the
// canonical init-pattern for long-running processes.
//
// BOOTSTRAP SHAPE, stated honestly (the Arena.ck fixed-region precedent):
// a fixed EIGHT-entry table (the `while<8>` walks carry the matching
// declared bound — capacity and bound move together), generic-free,
// word-sized tick messages until MA4's codec. Since MA3c-2b an entry
// carries TWO message words and a KIND: `register` (kind 1) fires a
// single-word `Mailbox::enqueue` — the MA3b shape, unchanged for its
// callers — and `register2` (kind 2) fires a two-word `Mailbox::enqueue2`
// (tag, payload) envelope, the scheduler's delivery.
//
// Region layout (two header words, then the entries):
//   word 0 (offset 0): capacity — the fixed entry count (8)
//   word 1 (offset 8): count — registrations so far (deregistered entries
//                      stay allocated with kind = 0; slot reuse is a
//                      later slice — 8 registrations per clock install)
//   entry i at byte 16 + i*56, SEVEN words — the mailbox is a TWO-WORD
//   `Region` value (`offset` then `size`) persisted through two adjacent
//   1-word slots and reconstructed at load (a 1-word `store::Region` would
//   silently persist a frame pointer; `Alloc::write<R>` is the eventual typed
//   home, plan_handles.md):
//     +0  interval    — the tick period, ns
//     +8  next_due    — the next fire instant, ns since the epoch
//     +16 mailbox.off — the target `Mailbox.ck` ring — Region.offset
//     +24 mailbox.sz  — the target `Mailbox.ck` ring — Region.size
//     +32 w0          — the first message word (the single word · the tag)
//     +40 w1          — the second message word (0 · the pair's payload)
//     +48 kind        — 0 deregistered · 1 single-word · 2 two-word pair

mod Clock

trait Error { hint: String }

data ClockFull composes Error {
  NoFreeEntry
}

data ClockMisuse composes Error {
  UnknownEntry,
  ZeroInterval
}

// Persist a two-word `Region` value (`offset` then `size`) into two adjacent
// 1-word slots of `r` at [at, at+8) — the lawful spelling for a multi-word
// value through the 1-word `store` leaf (a bare `store::Region` would
// silently persist a frame pointer). `Alloc::write<R>` is the eventual typed
// home (plan_handles.md).
fn store_region(r: Region, at: usize, value: Region) -> Unit {
  Floor::store::<usize>(Floor::address_at(r, at), value.offset);
  Floor::store::<usize>(Floor::address_at(r, at + 8::usize), value.size);
}

// Reconstruct the two-word `Region` persisted at [at, at+8) of `r` — the load
// half of `store_region`.
fn load_region(r: Region, at: usize) -> Region =
  Region { offset: Floor::load::<usize>(Floor::address_at(r, at)), size: Floor::load::<usize>(Floor::address_at(r, at + 8::usize)) }

// Acquire the fixed-capacity timer table and write its header (capacity 8,
// count 0 — stored explicitly, the Arena::install precedent).
fn install() -> Region {
  let clock = Alloc::os_acquire(512::usize);
  Floor::store::<Int>(Floor::address_at(clock, 0::usize), 8);
  Floor::store::<Int>(Floor::address_at(clock, 8::usize), 0);
  clock
}

// Register "every `interval` ns, enqueue `msg` into `mailbox`": append an
// entry with next_due = now + interval and hand back its index — THE handle
// the caller's `defer Clock::deregister(clock, t)` stops it with (the tick
// lifecycle law). A full table or a non-positive interval RAISES —
// designed-in, never a silent drop or a zero-period spin.
fn register(clock: Region, interval: Int, mailbox: Region, msg: Int) -> Int {
  enroll(clock, interval, mailbox, msg, 0, 1)
}

// Register a TWO-WORD tick (MA3c-2b): every `interval` ns, enqueue the
// (tag, payload) envelope into `mailbox` via `Mailbox::enqueue2` — the
// scheduler's delivery (`tag` = the target receive slot's 0-based
// declaration index, hand-stamped in the bootstrap spelling; `msg` = the
// message word its binder receives). Same handle/guard laws as `register`.
fn register2(clock: Region, interval: Int, mailbox: Region, tag: Int, msg: Int) -> Int {
  enroll(clock, interval, mailbox, tag, msg, 2)
}

// The shared append: the guards run in statement position (LC10's
// sanctioned may-raise slots), then the six entry words land and the count
// grows. Returns the entry index — the deregister handle.
fn enroll(clock: Region, interval: Int, mailbox: Region, w0: Int, w1: Int, kind: Int) -> Int {
  guard_interval(interval);
  guard_free(clock);
  let count = Floor::load::<Int>(Floor::address_at(clock, 8::usize));
  let off = count * 56;
  let base = 16 + off;
  Floor::store::<Int>(Floor::address_at(clock, base::usize), interval);
  let now = Time::now();
  Floor::store::<Int>(Floor::address_at(clock, base::usize + 8::usize), now + interval);
  store_region(clock, base::usize + 16::usize, mailbox);
  Floor::store::<Int>(Floor::address_at(clock, base::usize + 32::usize), w0);
  Floor::store::<Int>(Floor::address_at(clock, base::usize + 40::usize), w1);
  Floor::store::<Int>(Floor::address_at(clock, base::usize + 48::usize), kind);
  Floor::store::<Int>(Floor::address_at(clock, 8::usize), count + 1);
  count
}

// Stop the tick at `entry` (the index `register`/`register2` returned):
// mark it deregistered (kind 0) — `check_due`/`next_due`/`active` skip it
// from now on. Called from the owner's `defer`, so a crashing owner
// deregisters too. An unknown entry RAISES (misuse — a wild index would be
// a wild write).
fn deregister(clock: Region, entry: Int) -> Int {
  guard_known(clock, entry);
  let off = entry * 56;
  let base = 16 + off;
  Floor::store::<Int>(Floor::address_at(clock, base::usize + 48::usize), 0);
  0
}

// Live registrations of any kind — the scheduler's drain-exit probe: 0
// means no tick can ever arrive again (with an empty mailbox, the kernel's
// exit condition). Scratch words: [0] the walk cursor, [8] the live total.
fn active(clock: Region) -> Int {
  let scratch = Alloc::os_acquire(64::usize);
  let count = Floor::load::<Int>(Floor::address_at(clock, 8::usize));
  while<8> Floor::load::<Int>(Floor::address_at(scratch, 0::usize)) < count {
    let i = Floor::load::<Int>(Floor::address_at(scratch, 0::usize));
    let base = 16 + i * 56;
    let kind = Floor::load::<Int>(Floor::address_at(clock, base::usize + 48::usize));
    let total = Floor::load::<Int>(Floor::address_at(scratch, 8::usize));
    Floor::store::<Int>(Floor::address_at(scratch, 8::usize), total + one_if_live(kind));
    Floor::store::<Int>(Floor::address_at(scratch, 0::usize), i + 1);
  }
  let live_total = Floor::load::<Int>(Floor::address_at(scratch, 8::usize));
  Alloc::os_release(scratch);
  live_total
}

// 1 for a live entry (either kind), 0 for a deregistered one.
fn one_if_live(kind: Int) -> Int {
  match kind == 0 {
    true  -> 0
    false -> 1
  }
}

// Nanoseconds until the earliest active entry is due, floored at 0 (already
// due), and 0 when nothing is active — the park's wait:
// `Time::sleep(Clock::next_due(clock, Time::now()))` sleeps exactly until
// there is work. Scratch words: [0] the walk cursor, [8] the best delta so
// far (-1 = none seen).
fn next_due(clock: Region, now: Int) -> Int {
  let scratch = Alloc::os_acquire(64::usize);
  Floor::store::<Int>(Floor::address_at(scratch, 8::usize), 0 - 1);
  let count = Floor::load::<Int>(Floor::address_at(clock, 8::usize));
  while<8> Floor::load::<Int>(Floor::address_at(scratch, 0::usize)) < count {
    let i = Floor::load::<Int>(Floor::address_at(scratch, 0::usize));
    consider(clock, i, now, scratch);
    Floor::store::<Int>(Floor::address_at(scratch, 0::usize), i + 1);
  }
  let best = Floor::load::<Int>(Floor::address_at(scratch, 8::usize));
  Alloc::os_release(scratch);
  match best < 0 {
    true  -> 0
    false -> best
  }
}

// Fire every due entry ONCE, in registration order (the deterministic
// tie-break), each RE-ANCHORED to now + interval (missed periods coalesce
// into the one fire — the locked multi-period catch-up decision); returns
// the number of ticks enqueued. Scratch words: [0] the walk cursor, [8] the
// fired total, [16] the per-entry fire gate.
fn check_due(clock: Region, now: Int) -> Int {
  let scratch = Alloc::os_acquire(64::usize);
  let count = Floor::load::<Int>(Floor::address_at(clock, 8::usize));
  while<8> Floor::load::<Int>(Floor::address_at(scratch, 0::usize)) < count {
    let i = Floor::load::<Int>(Floor::address_at(scratch, 0::usize));
    let fired = fire_entry(clock, i, now, scratch);
    let total = Floor::load::<Int>(Floor::address_at(scratch, 8::usize));
    Floor::store::<Int>(Floor::address_at(scratch, 8::usize), total + fired);
    Floor::store::<Int>(Floor::address_at(scratch, 0::usize), i + 1);
  }
  let fired_total = Floor::load::<Int>(Floor::address_at(scratch, 8::usize));
  Alloc::os_release(scratch);
  fired_total
}

// One entry's conditional fire, via the `while<1>` one-pass conditional (a
// may-raise call — `Mailbox::enqueue`/`enqueue2` may raise MailboxFull —
// cannot sit in a match arm, LC10's operand rule; a loop-body statement is
// sanctioned): the gate word holds is_due × kind, so the kind-1 pass fires
// the single-word enqueue and the kind-2 pass the two-word envelope; each
// re-anchors next_due to now + interval (the coalesce — never due +
// interval, which would leave a stalled entry still due), then clears the
// gate. Returns 1 fired / 0 not due.
fn fire_entry(clock: Region, i: Int, now: Int, scratch: Region) -> Int {
  let off = i * 56;
  let base = 16 + off;
  let kind = Floor::load::<Int>(Floor::address_at(clock, base::usize + 48::usize));
  let due = Floor::load::<Int>(Floor::address_at(clock, base::usize + 8::usize));
  let should = is_due(kind, due, now);
  Floor::store::<Int>(Floor::address_at(scratch, 16::usize), should * kind);
  while<1> Floor::load::<Int>(Floor::address_at(scratch, 16::usize)) == 1 {
    let mailbox = load_region(clock, base::usize + 16::usize);
    let w0 = Floor::load::<Int>(Floor::address_at(clock, base::usize + 32::usize));
    Mailbox::enqueue(mailbox, w0);
    re_anchor(clock, base, now);
    Floor::store::<Int>(Floor::address_at(scratch, 16::usize), 0);
  }
  while<1> Floor::load::<Int>(Floor::address_at(scratch, 16::usize)) == 2 {
    let mailbox = load_region(clock, base::usize + 16::usize);
    let w0 = Floor::load::<Int>(Floor::address_at(clock, base::usize + 32::usize));
    let w1 = Floor::load::<Int>(Floor::address_at(clock, base::usize + 40::usize));
    Mailbox::enqueue2(mailbox, w0, w1);
    re_anchor(clock, base, now);
    Floor::store::<Int>(Floor::address_at(scratch, 16::usize), 0);
  }
  should
}

// The coalescing re-anchor (the locked multi-period catch-up decision):
// next_due = now + interval, off check_due's `now` parameter.
fn re_anchor(clock: Region, base: Int, now: Int) -> Int {
  let interval = Floor::load::<Int>(Floor::address_at(clock, base::usize));
  Floor::store::<Int>(Floor::address_at(clock, base::usize + 8::usize), now + interval);
  0
}

// Whether a live entry is due: live (kind != 0) AND now has reached next_due.
fn is_due(kind: Int, due: Int, now: Int) -> Int {
  match kind == 0 {
    true  -> 0
    false -> match due > now {
      true  -> 0
      false -> 1
    }
  }
}

// next_due's per-entry step: a live entry offers its clamped delta as a
// minimum candidate; deregistered entries offer nothing.
fn consider(clock: Region, i: Int, now: Int, scratch: Region) -> Int {
  let off = i * 56;
  let base = 16 + off;
  let kind = Floor::load::<Int>(Floor::address_at(clock, base::usize + 48::usize));
  match kind == 0 {
    true  -> 0
    false -> improve(clock, base, now, scratch)
  }
}

// Offer one active entry's wait (due - now, floored at 0) against the best
// so far (scratch word 8; -1 = none yet).
fn improve(clock: Region, base: Int, now: Int, scratch: Region) -> Int {
  let due = Floor::load::<Int>(Floor::address_at(clock, base::usize + 8::usize));
  let delta = due - now;
  let clamped = floor_zero(delta);
  let best = Floor::load::<Int>(Floor::address_at(scratch, 8::usize));
  match best < 0 {
    true  -> take_best(scratch, clamped)
    false -> match clamped < best {
      true  -> take_best(scratch, clamped)
      false -> 0
    }
  }
}

// Write a new best wait into the scratch minimum.
fn take_best(scratch: Region, value: Int) -> Int {
  Floor::store::<Int>(Floor::address_at(scratch, 8::usize), value);
  0
}

// A negative wait is "already due": floor it to 0 (sleep(0) returns
// immediately — Time.ck's no-wait case).
fn floor_zero(v: Int) -> Int {
  match v < 0 {
    true  -> 0
    false -> v
  }
}

// The registration-bound check: a full table RAISES (the Mailbox-full
// shape — capacity violations are designed-in, never silent).
fn guard_free(clock: Region) -> Int effect Panic {
  let capacity = Floor::load::<Int>(Floor::address_at(clock, 0::usize));
  let count = Floor::load::<Int>(Floor::address_at(clock, 8::usize));
  match count == capacity {
    true  -> Panic::raise(ClockFull::NoFreeEntry, "the clock's fixed 8-entry timer table is full; deregister a tick, or wait for the entry-reuse slice")
    false -> 0
  }
}

// The interval domain check: a tick period under 1 ns would be a spin —
// exactly what the park exists to prevent.
fn guard_interval(interval: Int) -> Int effect Panic {
  match interval < 1 {
    true  -> Panic::raise(ClockMisuse::ZeroInterval, "a tick interval must be at least 1 nanosecond; a zero or negative period would spin — indefinite execution lives in the park, never in a loop")
    false -> 0
  }
}

// The deregister range check: an index outside the registered entries would
// be a wild write — RAISE, never write wild.
fn guard_known(clock: Region, entry: Int) -> Int effect Panic {
  let count = Floor::load::<Int>(Floor::address_at(clock, 8::usize));
  match entry < 0 {
    true -> Panic::raise(ClockMisuse::UnknownEntry, "the tick entry handle is not one this clock registered; deregister takes exactly the index register returned")
    false -> match entry < count {
      true  -> 0
      false -> Panic::raise(ClockMisuse::UnknownEntry, "the tick entry handle is not one this clock registered; deregister takes exactly the index register returned")
    }
  }
}
