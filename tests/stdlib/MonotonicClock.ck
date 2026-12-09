// MonotonicClock.ck — the provider of `Clock` every program has: a time in nanoseconds, written as the Floor's
// `Timespec` of whole seconds and the nanoseconds past them, which the Floor leaves `monotonic` and `sleepUntil` read
// and wait on. A test's run calls its mock instead, which never sleeps: its time starts at 0, `sleepUntil` moves it on
// to the deadline and counts the sleep in `sleeps`, and a deadline already past leaves it where it is, as the clock
// never steps back. A reading past the Int answers the Int's greatest value, and the mock's count of sleeps rolls over
// past it. A test reads them as `MonotonicClock::mock.time` and `MonotonicClock::mock.sleeps`.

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

fn now() -> Int {
   let mut time: Timespec = Timespec { seconds: 0, nanoseconds: 0 };
   Floor::monotonic(time);
   Int::clamp(time.seconds * nanoseconds_per_second + time.nanoseconds)
}

fn sleepUntil(at: Int) -> Unit {
   let seconds: Int = at / nanoseconds_per_second;
   let nanoseconds: Int = at rem nanoseconds_per_second;
   Floor::sleepUntil(Timespec { seconds: seconds, nanoseconds: nanoseconds })
}
