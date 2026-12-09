// MonotonicClock.ck — the provider of `Clock` every program has: a time in nanoseconds, written as the Floor's
// `Timespec` of whole seconds and the nanoseconds past them, which the Floor leaves `monotonic` and `sleepUntil` read
// and wait on. A test's run calls its mock instead, which never sleeps: its time starts at 0, `sleepUntil` moves it on
// to the deadline and counts the sleep in `sleeps`, and a deadline already past leaves it where it is, as the clock
// never steps back. A test reads them as `MonotonicClock::mock.time` and `MonotonicClock::mock.sleeps`. Its arithmetic
// calls the Floor's integer leaves by name, not the operators: a compiler test may give the stdlib an Operators.ck that
// declares none of them.

mod MonotonicClock provides Clock

mock {
   let mut time: Int = 0;
   let mut sleeps: Int = 0;

   fn now() -> Int = time

   fn sleepUntil(at: Int) -> Unit {
      if Floor::sgt<i64>(at, time) {
         mut time with at;
      } else {
      }
      mut sleeps with Floor::iadd<i64>(sleeps, 1);
   }
}

const nanoseconds_per_second: Int = 1_000_000_000;

fn now() -> Int {
   let mut time: Timespec = Timespec { seconds: 0, nanoseconds: 0 };
   Floor::monotonic(time);
   let whole: Int = Floor::imul<i64>(time.seconds, nanoseconds_per_second);
   Floor::iadd<i64>(whole, time.nanoseconds)
}

fn sleepUntil(at: Int) -> Unit {
   let seconds: Int = Floor::sdiv<i64>(at, nanoseconds_per_second);
   let nanoseconds: Int = Floor::srem<i64>(at, nanoseconds_per_second);
   Floor::sleepUntil(Timespec { seconds: seconds, nanoseconds: nanoseconds })
}
