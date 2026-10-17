// AssertActor — the test run's verdict aggregator, AS AN ORDINARY ACTOR
// (slice 3d, 2026-08-14). Nothing here is special: a `provides` head, five
// `let mut` state fields, handlers that mutate them with the one mutation
// operator, and a `receive` slot. It is `Counter` from
// `a_stateful_provider_operation_dispatches_from_a_free_fn` with a job.
//
// THE NAME IS `AssertActor`, NEVER `Assert` — one name, one meaning,
// project-wide (CLAUDE.md §4, docs/principles.md §5): the EFFECT owns
// `Assert`. `actor Counter provides Tally` is the landed pattern; this is
// `actor AssertActor provides Verdict`.
//
// WHAT IT REPLACES. The verdict state used to live in two `Alloc`-acquired
// regions reached through `Test.ck`'s ambient `ck_test_cell` — the four
// `= intrinsic` special forms (`arm`/`head`/`entries`/`disarm`) that WERE the
// whole condemned-compound allow-list. `Assert::check` at arbitrary depth had
// no other way back to the running test's state. It has one now, and it is
// the language's own: a declared instance's location is a compile-time fact
// (owner ruling #43), so the sink's `Verdict::observe` resolves to THIS
// instance through the generated forwarder — the placed root Supervisor's
// cell, this instance's placed field in the program plex, and its roster
// position, all three settled by the compiler. No ambient cell, no threading,
// no runtime search.
//
// THE `receive` SLOT IS THE REGISTRATION. An actor REGISTERS when it starts
// only if it declares a receive set (`Supervisor.ck`, owner ruling #38); a
// receive-less actor started below a supervisor is TRANSIENT — never
// registered, region freed at its own `spawn`'s end — and therefore holds no
// state to provide from (`InstanceBinding::Transient` → E0505). So the slot
// below is what makes this instance persistent, placed and reachable, exactly
// as `Counter`'s is in the cell named above. Nothing sends `Wake` today: the
// sink calls the operations synchronously, because the assert tier's call is
// synchronous. The slot is a declaration, not a dead handler.
//
// THE BOUNDS, DECLARED. The failed-assert entries are laid down in the region
// `Test::run_one` acquires and releases around each test — the same 4096-byte
// per-test region the retired cell held, with the same honest bound stated
// where it always was (`Test.ck`): a test whose failed-assert entries exceed
// it would overrun, and the corpus is orders of magnitude below. This page
// adds no capacity of its own; the region arrives as a parameter and the
// cursor into it is this actor's state.
//
// THE WIRE IS UNMOVED. `record_failure` lays down `ck_rt::wire`'s exact
// `FailedAssert` encoding and `failed_event` the exact `TestFailed` head — the
// same store order, the same offsets, the same two-`write_bytes`-on-one-fd
// framing the retired `Test.ck` used, moved verbatim from the ambient regions
// onto this actor's own. A meta consumer cannot tell the channel changed,
// which is the point:
//
//   [c] kind u8 (0 Soft — the zero-filled/spill byte, never stored)
//   [c+1..c+5) pred_len u32 · [c+5..c+5+p) predicate bytes
//   [c+5+p] hint present u8 (1) · [c+6+p..c+10+p) hint_len u32
//   [c+10+p..c+10+p+h) hint bytes · then site file/start/end u32×3
//   entry size 22+p+h
//
// The word-store framing law (Meta.ck's header) holds at runtime offsets too:
// offsets strictly increase, each store's zero high-bytes are overwritten by
// the next field, and the final store's 4-byte spill lands in the next entry's
// kind byte (0) — overwritten again by that entry's first store if one
// follows, shipped as the correct zero if not.

mod AssertActor

// The registration slot's message. See the header: an actor without a receive
// set never registers, and an unregistered instance cannot be placed or
// reached.
record Wake {
  n: Int,
}

actor AssertActor provides Verdict {
  // The running test's wire-entry region, adopted at `opened` and handed back
  // by its owner after `closed` — a `Region` is a two-word POD record, stored
  // whole.
  let mut entries: Region = Region { offset: 0::usize, size: 0::usize };
  // The running test's meta-stream actor id, so an observation arriving at
  // arbitrary depth is reported under the test that is actually running.
  let mut current: Int = 0;
  // The entry cursor and the failed-assert count of the RUNNING test.
  let mut cursor: Int = 0;
  let mut count: Int = 0;
  // The SUITE tally: how many tests have failed across the whole run. This is
  // the number `TestBootstrap::finish` returns as the exit code.
  let mut failures: Int = 0;

  fn spawn() -> Unit {}

  fn receive<Wake>(m: Wake) -> Unit {}

  fn opened(actor_id: Int, entry_region: Region) -> Unit {
    mut entries with entry_region;
    mut current with actor_id;
    mut cursor with 0;
    mut count with 0;
  }

  // The sink's one call: observe, then route. Execution ALWAYS continues — an
  // assert is a NON-FATAL meta observation
  // (decisions-assert-model.md · [[assert-as-meta-observation]]).
  fn observe(passed: Int, text: String, hint: String, site_file: Int, site_start: Int, site_end: Int) -> Unit {
    Meta::assert_evaluated(current, passed, text, hint, site_file, site_start, site_end);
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
  // §2a desugar threads, and a local of that name SHADOWS it
  // (`spawn_binder_named_c_shadows_the_receiver`), which silently turns every
  // state mutation below into a mutation of an `Int` local.
  fn record_failure(text: String, hint: String, site_file: Int, site_start: Int, site_end: Int) -> Int {
    let p = Meta::str_len(text);
    let h = Meta::str_len(hint);
    let at = cursor;
    Floor::store::<Int>(Floor::address_at(entries, at::usize + 1::usize), p);
    Meta::append_str(entries, at + 5, text);
    Floor::store::<Int>(Floor::address_at(entries, (at::usize + 5::usize) + p::usize), 1);
    Floor::store::<Int>(Floor::address_at(entries, (at::usize + 6::usize) + p::usize), h);
    Meta::append_str(entries, (at + 10) + p, hint);
    Floor::store::<Int>(Floor::address_at(entries, ((at::usize + 10::usize) + p::usize) + h::usize), site_file);
    Floor::store::<Int>(Floor::address_at(entries, ((at::usize + 14::usize) + p::usize) + h::usize), site_start);
    Floor::store::<Int>(Floor::address_at(entries, ((at::usize + 18::usize) + p::usize) + h::usize), site_end);
    // The next cursor is bound before it is stored: `mut … with` over an
    // expression built from two call results is the WithMutTarget shape that
    // does not lower (LC10's let-binding discipline).
    let next = ((at + 22) + p) + h;
    mut cursor with next;
    mut count with (count + 1);
    0
  }

  // Close the running test: emit its verdict and return the test's own flag.
  // The two regions are NOT released here — the frame that acquired them
  // releases them (`Test::run_one`), one owner per region.
  fn closed(actor_id: Int, name: String, head: Region) -> Int {
    verdict(actor_id, name, head)
  }

  // The verdict emit: no failed assert is `TestPassed`; one or more ships the
  // accumulated `TestFailed` record.
  fn verdict(actor_id: Int, name: String, head: Region) -> Int {
    match count == 0 {
      true  -> passed_event(actor_id, name)
      false -> failed_event(actor_id, name, head)
    }
  }

  // The passing exit's event: `TestPassed` (wire tag 6) with the real name.
  fn passed_event(actor_id: Int, name: String) -> Int {
    Meta::test_passed(actor_id, name);
    0
  }

  // The failing exit's event: finish the `TestFailed` record head (tag, actor,
  // name, then body length = 13 + name + entries, the MA3b verdict-time
  // timestamp at 4, and the failed count at its wire slot — the length store's
  // spill over bytes 4..8 is overwritten by the timestamp; the count store's
  // spill stays outside the shipped window) and append head + entries to the
  // stream as two ordered writes on the one O_APPEND fd, closed after both
  // (MA1.0 — `Floor::close`(3), the same per-emit fd discipline as `Meta.ck`).
  // Then the SUITE tally grows: this is the aggregation the exit code reads.
  fn failed_event(actor_id: Int, name: String, head: Region) -> Int {
    let n = Meta::str_len(name);
    Floor::store::<Int>(Floor::address_at(head, 12::usize), 7);
    Floor::store::<Int>(Floor::address_at(head, 13::usize), actor_id);
    Floor::store::<Int>(Floor::address_at(head, 17::usize), n);
    Meta::append_str(head, 21, name);
    Floor::store::<Int>(Floor::address_at(head, 0::usize), (13 + n) + cursor);
    Floor::store::<Int>(Floor::address_at(head, 4::usize), Time::now());
    Floor::store::<Int>(Floor::address_at(head, 21::usize + n::usize), count);
    let fd = Floor::openat(-100, "meta.stream\0"::String, 1089, 420);
    Floor::write_bytes(fd, head, 25 + n);
    Floor::write_bytes(fd, entries, cursor);
    Floor::close(fd);
    mut failures with (failures + 1);
    1
  }

  fn suite() -> Int {
    failures
  }

  // The run owner's explicit kill (owner ruling #39). `stop()` deregisters
  // this instance, and program exit IS the registry emptying (§3a) — so this
  // is what lets the suite end rather than idle forever.
  fn halt() -> Unit {
    stop();
  }
}
