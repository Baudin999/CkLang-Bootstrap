// Time.ck — the effect a program reads the time with and waits on it with. A time is the nanoseconds on the machine's
// monotonic clock, which counts on from a point fixed at boot and never steps back: an Int, whose 63 bits hold some
// 292 years of it. `Clock::now()` answers the time now; `Clock::sleepUntil(at)` returns once the time is `at`, and at
// once when it is past `at` already, so a program that wakes late catches up and never drifts. Only a function whose
// row names `Clock` calls it. Its provider is MonotonicClock.ck, whose mock a test's run calls in its place.

mod Time

effect Clock {
   fn now() -> Int
   fn sleepUntil(at: Int) -> Unit
}
