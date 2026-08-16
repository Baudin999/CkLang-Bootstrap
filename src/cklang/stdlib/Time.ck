// Time — impl: the wall clock, PURE CkLang over the MA3b `clock_gettime`(228)
// leaf. Public surface + prose in Time.ckh.
//
// THIS ROOT'S COPY IS DIVERGENT (plan_stdlib.md §2.2) and it is divergent in
// exactly one way: the kernel's `timespec` out-struct is a region the CALLER
// owns. On `tests/corpus/stdlib` this fn acquires its own scratch and hands it
// back (`Alloc::os_acquire`/`os_release`, two condemned sites); here the
// timespec is written into memory the COMPILER placed — the verdict
// aggregator's own `clock` state field, whose size and location are numbers
// the compiler computed from the actor's record fold
// (docs/sizes.md · "The composition": `actor_size = header + sizeof(state)`;
// a declared instance's location is a compile-time fact, owner ruling #43).
// Nothing here acquires, grows, or releases: `scratch` arrives placed.
//
// THE UNIT IS NANOSECONDS (MA3b): the meta-stream wire envelope is locked as
// ns-since-epoch — this unit's only consumer on this root — integer division
// does not lower yet, and i64 ns holds until 2262. `now` reads CLOCK_REALTIME
// (id 0) so every timestamp comes off one clock.
//
// `sleep`/`park`/`SleepBound` are NOT here. Nothing in this root's closure
// parks, and plan_stdlib.md §3 admits a module by the closure's demand, never
// speculatively — so the park enters the day something waits, with its own
// caller and its own placed timespec.

mod Time

// Nanoseconds since the Unix epoch: one `clock_gettime` into the caller's
// placed `timespec` (two words — tv_sec at byte 0, tv_nsec at byte 8),
// composed as sec * 1e9 + nsec. The kernel result is discarded (CLOCK_REALTIME
// cannot fail with a valid pointer — the FS2 result-discard precedent).
fn now(scratch: Region) -> Int {
  Floor::clock_gettime(0, scratch);
  let sec = Floor::load::<Int>(Floor::address_at(scratch, 0::usize));
  let nsec = Floor::load::<Int>(Floor::address_at(scratch, 8::usize));
  let scaled = sec * 1000000000;
  scaled + nsec
}
