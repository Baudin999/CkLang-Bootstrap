// MonotonicClock.ck — the provider of `Clock` every program has: a time in nanoseconds on Linux's monotonic clock,
// CLOCK_MONOTONIC, which counts on from a point fixed at boot and never steps back, written as the Floor's `Timespec`
// of whole seconds and the nanoseconds past them, which the Floor leaves `clock_gettime` reads and `clock_nanosleep`
// waits until, at that time on the clock, TIMER_ABSTIME. A reading the kernel fails crashes the program, as the
// machine failing under it; a wait the kernel ends early returns early.
//
// A test's run calls its mock instead, which never sleeps: its time starts at 0, `sleepUntil` moves it on to the
// deadline and counts the sleep in `sleeps`, and a deadline already past leaves it where it is, as the clock never
// steps back. A reading past the Int answers the Int's greatest value, and the mock's count of sleeps rolls over past
// it. A test reads them as `MonotonicClock::mock.time` and `MonotonicClock::mock.sleeps`.

mod MonotonicClock provides Clock

mock {
   let mut time: Int = 0;
   let mut sleeps: Int = 0;

   fn now() -> Int = time

   fn sleepUntil(at: Int) -> Unit {
      if at > time {
         mut time with at;
      }
      mut sleeps with Int::wrap(sleeps + 1);
   }
}

const nanoseconds_per_second: Int = 1_000_000_000;

// Linux's CLOCK_MONOTONIC, the clock the provider reads and waits on.
const monotonic: Int = 1;

// Linux's TIMER_ABSTIME, the flag that has clock_nanosleep wait until a time on the clock, not for a span.
const absolute_time: Int = 1;

fn now() -> Int {
   let mut time: Timespec = Timespec { seconds: 0, nanoseconds: 0 };
   match Floor::clock_gettime(monotonic, time) {
   | Unit => {}
   | e: Errno => MachineFailure::crashed("clock_gettime", e)
   }
   Int::clamp(time.seconds * nanoseconds_per_second + time.nanoseconds)
}

// A wait until a time on the clock leaves no time it did not wait, so the kernel never writes `remaining`.
fn sleepUntil(at: Int) -> Unit {
   let seconds: Int = at / nanoseconds_per_second;
   let nanoseconds: Int = at rem nanoseconds_per_second;
   let mut remaining: Timespec = Timespec { seconds: 0, nanoseconds: 0 };
   match Floor::clock_nanosleep(monotonic, absolute_time, Timespec { seconds: seconds, nanoseconds: nanoseconds }, remaining) {
   | Unit => {}
   | Errno => {}
   }
}
