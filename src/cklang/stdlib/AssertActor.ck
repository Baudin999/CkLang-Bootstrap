// AssertActor — the test run's verdict aggregator, AS AN ORDINARY ACTOR.
// Nothing here is special: a `provides` head, `let mut` state fields, handlers
// that mutate them with the one mutation operator, and a `receive` slot. It is
// `Counter` with a job.
//
// THE NAME IS `AssertActor`, NEVER `Assert` — one name, one meaning,
// project-wide (Law 2): the EFFECT owns `Assert`.
//
// ── THIS PAGE IS WHERE THE TEST FLOOR'S MEMORY LIVES ──────────────────────
//
// The bootstrap's root frames every wire record in a region acquired and
// released around the use of it: `Test::run_one` takes two 4096-byte regions
// per test and hands them back (4 condemned sites), and each `Meta` emit takes
// one of its own (16 more). This root's copy diverges (plan_stdlib.md §2.2)
// on exactly that: THE BUFFERS ARE DECLARED STATE.
//
//   `wire` and `entries` are two 4096-byte fields of this actor's record, and
//   `clock` is the kernel's 16-byte `timespec`. Their SIZE is the record fold
//   the compiler computes (docs/sizes.md · "The composition":
//   `actor_size = header + sizeof(state)`, and every size is Σ and max over
//   `T.size`); their LOCATION is this declared instance's placed field, a
//   compile-time fact (owner ruling #43) — the same fact that lets
//   `Assert::soft_check`, ten frames deep inside a test body, reach `observe`
//   with nothing threaded. Not one byte is acquired, grown, or released: the
//   4096 the bootstrap's comment declared as its bound is now a number in a
//   type, and the one buffer is OVER-WRITTEN per record and per test — the
//   ring discipline (CLAUDE.md §4), never a pool and never a reset arena.
//
// The tests are strictly sequential — the emitted entry calls `Test::run_one`
// once per `test fn`, in declaration order — so one buffer serves them all.
// `opened` is what makes reuse honest: it re-zeroes the entry buffer's leading
// kind byte, the one byte the bootstrap's freshly-`mmap`'d region used to get
// for free. Nothing else in the framing depends on a zero it did not write
// (Meta.ck · "THE ZERO-FILL IS NOT ASSUMED").
//
// HOW THE BUFFERS ARE ADDRESSED: by their record-layout offsets over this
// instance's own base — the Supervisor.ck word-level idiom, under the record
// layout law (compiler-appended `id`+`sup`+`tick` header, then the actor-scope
// bindings in declaration order, no padding):
//
//   byte    0: id (ActorId)          — compiler-appended header
//   byte    8: sup (usize)           — compiler-appended header
//   byte   16: tick (TickHandle)     — compiler-appended header
//   byte   24: current   — the running test's meta-stream actor id
//   byte   32: cursor    — the entry buffer's write position
//   byte   40: count     — the running test's failed-assert count
//   byte   48: failures  — the SUITE tally (the exit code)
//   byte   56: clock     — the kernel's `timespec` (16 B)
//   byte   72: wire      — one wire record (4096 B)
//   byte 4168: entries   — the failed-assert entries (4096 B)
//
// The base itself is the ordinary registry read every instance is reached
// through: `Supervisor::base_of(self.sup, self.id)` — this actor's row in the
// root's table, the same resolution a send uses. Nothing ambient, nothing
// global, no address cached across a respawn.
//
// THE `receive` SLOT IS THE REGISTRATION. An actor REGISTERS when it starts
// only if it declares a receive set (owner ruling #38); a receive-less actor
// started below a supervisor is TRANSIENT — never registered, region freed at
// its own `spawn`'s end — and therefore holds no state to provide from
// (E0505, probed on this root 2026-08-16). So the slot below is what makes
// this instance persistent, placed and reachable. Nothing sends `Wake`: the
// sink calls the operations synchronously, because the assert tier's call is
// synchronous. The slot is a declaration, not a dead handler.
//
// THE WIRE IS UNMOVED. `record_failure` lays down `ck_rt::wire`'s exact
// `FailedAssert` encoding and `failed_event` the exact `TestFailed` head — the
// same store order, the same offsets, the same two-`write_bytes`-on-one-fd
// framing. A meta consumer cannot tell the channel changed, which is the
// point:
//
//   [c] kind u8 (0 Soft) · [c+1..c+5) pred_len u32 · [c+5..c+5+p) predicate
//   [c+5+p] hint present u8 (1) · [c+6+p..c+10+p) hint_len u32
//   [c+10+p..c+10+p+h) hint bytes · then site file/start/end u32×3
//   entry size 22+p+h
//
// The word-store framing law holds at runtime offsets too: offsets strictly
// increase, each store's zero high-bytes are overwritten by the next field,
// and the final store's 4-byte spill lands in the next entry's kind byte (0) —
// overwritten again by that entry's first store if one follows, shipped as the
// correct zero if not.
//
// HONEST BOUNDS, DECLARED. A test name longer than ~4000 bytes, or failed
// entries past the 4096-byte entry buffer, would overrun the declared fields.
// That bound is now a TYPE (`W512`), not a comment on a syscall argument; the
// compiler's own suite is orders of magnitude below both.

mod AssertActor

// ── The buffer types: bounded storage whose size the compiler computes ─────
//
// Eight words, eight of those, eight of THOSE: `sizeof::<W512>()` is 4096, an
// ordinary Σ over `T.size` with no new law at any tier (docs/sizes.md). A
// record is the only way to spell "this many bytes, placed"; the nesting is
// how 512 words are spelled without 512 declarations.
record W2 { a: usize, b: usize }
record W8 { a: usize, b: usize, c: usize, d: usize, e: usize, f: usize, g: usize, h: usize }
record W64 { a: W8, b: W8, c: W8, d: W8, e: W8, f: W8, g: W8, h: W8 }
record W512 { a: W64, b: W64, c: W64, d: W64, e: W64, f: W64, g: W64, h: W64 }

// The field defaults the generated lifecycle runs at spawn. A default is an
// expression, so the zero of each width is one fn, not one literal per word.
fn z2() -> W2 = W2 { a: 0::usize, b: 0::usize }
fn z8() -> W8 = W8 { a: 0::usize, b: 0::usize, c: 0::usize, d: 0::usize, e: 0::usize, f: 0::usize, g: 0::usize, h: 0::usize }
fn z64() -> W64 = W64 { a: z8(), b: z8(), c: z8(), d: z8(), e: z8(), f: z8(), g: z8(), h: z8() }
fn z512() -> W512 = W512 { a: z64(), b: z64(), c: z64(), d: z64(), e: z64(), f: z64(), g: z64(), h: z64() }

// The state-field offsets, per the record layout law — the header comment's
// table, in exactly one place each (the Supervisor.ck idiom).
fn clock_off() -> usize = 56::usize
fn wire_off() -> usize = 72::usize
fn entries_off() -> usize = 4168::usize
fn clock_size() -> usize = 16::usize
fn buf_size() -> usize = 4096::usize

// The registration slot's message. See the header: an actor without a receive
// set never registers, and an unregistered instance cannot be placed or
// reached.
record Wake {
  n: Int,
}

actor AssertActor provides Verdict {
  // The running test's meta-stream actor id, so an observation arriving at
  // arbitrary depth is reported under the test that is actually running.
  let mut current: Int = 0;
  // The entry cursor and the failed-assert count of the RUNNING test.
  let mut cursor: Int = 0;
  let mut count: Int = 0;
  // The SUITE tally: how many tests have FAILED across the whole run. This is
  // the number `TestBootstrap::finish` returns as the exit code.
  let mut failures: Int = 0;
  // The three placed buffers — the whole reason this page exists. Declared
  // here, sized by the compiler, over-written for the life of the run.
  let mut clock: W2 = z2();
  let mut wire: W512 = z512();
  let mut entries: W512 = z512();

  fn spawn() -> Unit {}

  fn receive<Wake>(m: Wake) -> Unit {}

  // This instance's own base: the ordinary registry read, `self.id`'s row in
  // the root's table at `self.sup`. Every buffer view below is an offset over
  // it — the record layout law, not a cached pointer.
  fn base() -> usize {
    Supervisor::base_of(self.sup, self.id)
  }

  // The kernel's `timespec` out-struct — `Time::now` writes two words here.
  fn clock_view() -> Region {
    Region { offset: base() + clock_off(), size: clock_size() }
  }

  // The one wire record under construction.
  fn wire_view() -> Region {
    Region { offset: base() + wire_off(), size: buf_size() }
  }

  // The running test's accumulated `FailedAssert` entries.
  fn entries_view() -> Region {
    Region { offset: base() + entries_off(), size: buf_size() }
  }

  // The emit timestamp, read into this actor's own placed `timespec`.
  fn stamp() -> Int {
    Time::now(clock_view())
  }

  // Open one test: adopt its id, clear the counters, re-zero the entry
  // buffer's leading kind byte (the one byte a fresh region used to hand the
  // bootstrap for free), and emit `TestStarted` with the real name.
  fn opened(actor_id: Int, name: String) -> Unit {
    current with mut actor_id;
    cursor with mut 0;
    count with mut 0;
    Floor::store::<Int>(Floor::address_at(entries_view(), 0::usize), 0);
    Meta::test_started(wire_view(), actor_id, name, stamp());
  }

  // The sink's one call: observe, then route. Execution ALWAYS continues — an
  // assert is a NON-FATAL meta observation
  // (decisions-assert-model.md · [[assert-as-meta-observation]]).
  fn observe(passed: Int, text: String, hint: String, site_file: Int, site_start: Int, site_end: Int) -> Unit {
    Meta::assert_evaluated(wire_view(), current, passed, text, hint, site_file, site_start, site_end, stamp());
    note(passed, text, hint, site_file, site_start, site_end);
  }

  // Route the outcome: a held predicate is done (the observation was emitted);
  // a failed one records. Returns a dummy `0` (the bootstrap's value-position
  // `match` shape — the caller discards it).
  fn note(passed: Int, text: String, hint: String, site_file: Int, site_start: Int, site_end: Int) -> Int {
    match passed == 0 {
      true  -> record_failure(text, hint, site_file, site_start, site_end)
      false -> 0
    }
  }

  // Append one wire-encoded `FailedAssert` entry at the cursor and advance the
  // cursor + count. The binder is `at`, never `c`: `c` is the receiver the
  // §2a desugar threads, and a local of that name SHADOWS it, which silently
  // turns every state mutation below into a mutation of an `Int` local.
  fn record_failure(text: String, hint: String, site_file: Int, site_start: Int, site_end: Int) -> Int {
    let entries_at = entries_view();
    let p = Meta::str_len(text);
    let h = Meta::str_len(hint);
    let at = cursor;
    Floor::store::<Int>(Floor::address_at(entries_at, at::usize + 1::usize), p);
    Meta::append_str(entries_at, at + 5, text);
    Floor::store::<Int>(Floor::address_at(entries_at, (at::usize + 5::usize) + p::usize), 1);
    Floor::store::<Int>(Floor::address_at(entries_at, (at::usize + 6::usize) + p::usize), h);
    Meta::append_str(entries_at, (at + 10) + p, hint);
    Floor::store::<Int>(Floor::address_at(entries_at, ((at::usize + 10::usize) + p::usize) + h::usize), site_file);
    Floor::store::<Int>(Floor::address_at(entries_at, ((at::usize + 14::usize) + p::usize) + h::usize), site_start);
    Floor::store::<Int>(Floor::address_at(entries_at, ((at::usize + 18::usize) + p::usize) + h::usize), site_end);
    // The next cursor is bound before it is stored: `with mut` over an
    // expression built from two call results is the WithMutTarget shape that
    // does not lower (LC10's let-binding discipline).
    let next = ((at + 22) + p) + h;
    cursor with mut next;
    count with mut (count + 1);
    0
  }

  // Close the running test: emit its verdict and return the test's own flag.
  // Nothing is released — nothing was acquired; the buffers are this
  // instance's own fields and the next test over-writes them.
  fn closed(actor_id: Int, name: String) -> Int {
    verdict(actor_id, name)
  }

  // The verdict emit: no failed assert is `TestPassed`; one or more ships the
  // accumulated `TestFailed` record.
  fn verdict(actor_id: Int, name: String) -> Int {
    match count == 0 {
      true  -> passed_event(actor_id, name)
      false -> failed_event(actor_id, name)
    }
  }

  // The passing exit's event: `TestPassed` (wire tag 6) with the real name.
  fn passed_event(actor_id: Int, name: String) -> Int {
    Meta::test_passed(wire_view(), actor_id, name, stamp());
    0
  }

  // The failing exit's event: finish the `TestFailed` record head (tag, actor,
  // name, then body length = 13 + name + entries, the verdict-time timestamp
  // at 4, and the failed count at its wire slot — the length store's spill
  // over bytes 4..8 is overwritten by the timestamp; the count store's spill
  // stays outside the shipped window) and append head + entries to the stream
  // as two ordered writes on the one O_APPEND fd, closed after both (MA1.0 —
  // the same per-emit fd discipline as `Meta.ck`). Then the SUITE tally grows:
  // this is the aggregation the exit code reads.
  fn failed_event(actor_id: Int, name: String) -> Int {
    let head = wire_view();
    let n = Meta::str_len(name);
    Floor::store::<Int>(Floor::address_at(head, 12::usize), 7);
    Floor::store::<Int>(Floor::address_at(head, 13::usize), actor_id);
    Floor::store::<Int>(Floor::address_at(head, 17::usize), n);
    Meta::append_str(head, 21, name);
    Floor::store::<Int>(Floor::address_at(head, 0::usize), (13 + n) + cursor);
    Floor::store::<Int>(Floor::address_at(head, 4::usize), stamp());
    Floor::store::<Int>(Floor::address_at(head, 21::usize + n::usize), count);
    let fd = Floor::openat(-100, "meta.stream\0"::String, 1089, 420);
    Floor::write_bytes(fd, head, 25 + n);
    Floor::write_bytes(fd, entries_view(), cursor);
    Floor::close(fd);
    failures with mut (failures + 1);
    1
  }

  fn suite() -> Int {
    failures
  }

  // The run owner's explicit kill (owner ruling #39). `stop()` deregisters
  // this instance, and program exit IS the registry emptying — so this is what
  // lets the suite end rather than idle forever.
  fn halt() -> Unit {
    stop();
  }
}
