// Time — impl: the wall clock + the park, PURE CkLang over the MA3b syscall
// pair (`Sys::clock_gettime`(228) / `Sys::nanosleep`(35)). Public surface +
// prose in Time.ckh. Nothing here is native: the kernel's `timespec` in/out
// structs are built and read back with ordinary `Memory` word ops over a
// per-call scratch region (the Bytes.ck cursor precedent — two extra
// syscalls per call, the correct-first bootstrap cost).
//
// THE UNIT IS NANOSECONDS, everywhere in the time floor (decided MA3b):
// (a) the meta-stream wire envelope is LOCKED as ns-since-epoch (ck_wire's
// `[4..12) timestamp u64` — stamping is this unit's primary consumer, no
// conversion); (b) integer `/` and `%` do not lower yet, so a second unit
// (ms) would need divisions that cannot compile — multiplication-only
// composition works in ns; (c) i64 ns holds until the year 2262.
//
// `now` reads CLOCK_REALTIME (id 0, the epoch clock) so timestamps and
// scheduling share ONE clock; a monotonic variant is one constant away when
// wall-clock jumps ever matter (a later slice, stated honestly).

mod Time

trait Error { hint: String }

data SleepBound composes Error {
  SubSecondOnly
}

// Nanoseconds since the Unix epoch: one `clock_gettime` into a scratch
// `timespec` (two words: tv_sec at byte 0, tv_nsec at byte 8), composed as
// sec * 1e9 + nsec. The kernel result is discarded (CLOCK_REALTIME cannot
// fail with a valid pointer — the FS2 result-discard precedent).
fn now() -> Int {
  let ts = Memory::os_acquire(64);
  Sys::clock_gettime(0, ts);
  let sec = Memory::load::<Int>(Memory::handle_at::<Int>(ts, 0));
  let nsec = Memory::load::<Int>(Memory::handle_at::<Int>(ts, 8));
  Memory::os_release(ts, 64);
  let scaled = sec * 1000000000;
  scaled + nsec
}

// Park the kernel for `ns` nanoseconds. `ns < 1` returns immediately (a
// zero/negative wait is a no-wait, the caller's "already due" case, never
// hidden). BOOTSTRAP DOMAIN: `ns` must stay under one second — splitting
// sec/nsec needs integer division, which does not lower yet — so a larger
// `ns` RAISES `SleepBound::SubSecondOnly` (designed-in, never a silent
// EINVAL no-op; the bounded-everything rule). The guard runs in STATEMENT
// position (LC10's sanctioned may-raise slots: statement / `let` / tail —
// a match arm is an operand), then the arms hold only the non-raising park.
// Returns a dummy `0` (the bootstrap value-position `match` shape).
fn sleep(ns: Int) -> Int {
  guard_domain(ns);
  match ns < 1 {
    true  -> 0
    false -> park(ns)
  }
}

// The domain check: one second is the honest ceiling until `/` lowers. The
// raise op itself may sit in an arm (the Arena::alloc precedent — it is an
// op, not a may-raise call).
fn guard_domain(ns: Int) -> Int {
  match ns > 999999999 {
    true  -> Panic::raise(SleepBound::SubSecondOnly, "Time::sleep's bootstrap domain is sub-second (integer division does not lower yet, so the timespec sec/nsec split cannot be computed); sleep in sub-second steps, or wait for the division slice")
    false -> 0
  }
}

// The park itself: build the `timespec` (tv_sec 0, tv_nsec ns) in a scratch
// region and `nanosleep` it. An early `-EINTR` return is IGNORED (the FS2
// result-discard precedent; re-sleeping the remainder is a later slice) —
// callers loop on their own deadline, so an early wake costs one extra pass,
// never correctness.
fn park(ns: Int) -> Int {
  let req = Memory::os_acquire(64);
  Memory::store::<Int>(Memory::handle_at::<Int>(req, 0), 0);
  Memory::store::<Int>(Memory::handle_at::<Int>(req, 8), ns);
  Sys::nanosleep(req, 0);
  Memory::os_release(req, 64);
  0
}
