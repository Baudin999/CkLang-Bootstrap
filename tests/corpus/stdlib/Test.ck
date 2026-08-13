// Test — impl: the test floor in CkLang (FS-test): one supervised,
// sequential run per `test fn` — `TestStarted` with the REAL name, the body
// dispatch, `TestPassed`/`TestFailed` off the per-test failed flag. Public
// surface + prose in Test.ckh. The emitted test entry (`ck_entry`) calls
// `run_one` once per discovered `test fn`, in declaration order, with
// sequential actor ids (1, 2, …) and returns the summed failure count as the
// suite exit code.
//
// A test emits NO actor-lifecycle or arena events — exactly the libc
// `ck_rt_run_test`'s stream (`TestStarted` · per-assert `AssertEvaluated` ·
// `TestPassed`|`TestFailed`), so the freestanding stream is shape-identical.
//
// THE BODY DISPATCH is one `Floor::call_indirect(behavior)` — the floor's
// control machine-op, one Cranelift `call_indirect` under that leaf's own
// declared `() -> ()` signature. `behavior` is the compiled body's address,
// taken by the emitted entry with `FuncAddr` and passed in as an `Address`;
// nothing in the CkLang surface can produce one (LC8 closure conversion is
// where the surface gets function values). The old arena/dispatch protocol
// rode `Supervisor.ck`'s special forms (`adopt`/`dispatch`/`evict`), which
// DIED with the routing slice (plan_actor_state.md §8); this replaces them
// with a floor leaf rather than reviving a compound.
//
// PER-TEST REGIONS + THE TEST CELL. A failed soft assert must reach the wire
// as a `FailedAssert` entry of this test's `TestFailed` record, but
// `Assert::soft_check` runs at arbitrary call sites with a fixed signature —
// the per-test state cannot be threaded (no mutable globals in the surface,
// the current-arena-cell situation). `run_one` therefore acquires two
// per-test regions and arms them into the two-`Region` test cell
// (`ck_test_cell`) via the `= intrinsic` special forms below; `Assert.ck`
// reads them back through `head()` / `entries()`.
//
//   HEAD region (4096 B) — the `TestFailed` record head + per-test header:
//     [0..4)   body length   — written at verdict time (word store; its spill
//                              over bytes 4..8 is immediately overwritten by
//                              the MA3b timestamp store at 4 — verdict-time
//                              stores stay strictly increasing: 0, 4, 21+n)
//     [12]     tag 7 · [13..17) actor · [17..21) name_len · [21..21+n) name
//     [21+n..25+n) failed count — written at verdict time; the store's spill
//                              lands PAST the head's `write_bytes` window, so
//                              it never ships
//     4048 name_len · 4056 actor id · 4064 failed flag · 4072 entries cursor
//     · 4088 failed count   — the header words, at the region's tail (zeroed
//                             by `os_acquire`, so only nonzero words store)
//   ENTRIES region (4096 B) — the wire-encoded `FailedAssert` entries,
//     appended at the cursor as asserts fail; shipped as the record's SECOND
//     `write_bytes` (the O_APPEND stream makes head + entries one record).
//
// Honest bounds, declared: a test name longer than ~4000 bytes or failed
// entries past the 4096-byte entries region would overrun the fixed regions
// (the bounded-everything bootstrap shape — growth is a later slice); the
// corpus is orders of magnitude below both.
//
// The `= intrinsic` special forms (pass-desugared over `ck_test_cell`, the
// Supervisor-form precedent — E0309-registered, no codegen target):
//
//   arm(head, entries)  →  store both whole Regions into the test cell
//   head()              →  load the head-region word
//   entries()           →  load the entries-region word
//   disarm()            →  zero both cell words
//
// THESE FOUR ARE THE WHOLE CONDEMNED-COMPOUND ALLOW-LIST
// (`ck_driver/tests/architecture/floor.rs`), and the dispatch slice did NOT
// retire them — it made them load-bearing for the first time. Before the
// dispatch, `Assert::soft_check` was never reached and the cell was dead
// weight; now it is the ONLY channel from an `Assert::check` at arbitrary
// depth inside a body back to the running test's regions. Retiring the four
// means giving `Assert` a different channel, which is the actor-state slice
// their justifications already name (CLAUDE.md §4: per-actor state replaces
// the ambient cell). Nothing here may become a fifth condemned form.

mod Test

// Run one `test fn` as a supervised sequential test: acquire and arm the
// per-test regions, emit `TestStarted` (real name), dispatch the compiled body
// through its address, emit the verdict off the failed flag the body's own
// asserts wrote, and hand back that flag (0 passed / 1 failed) for the suite
// sum.
fn run_one(actor_id: Int, name: String, behavior: Address) -> Int {
  let head = Alloc::os_acquire(4096::usize);
  let entry_region = Alloc::os_acquire(4096::usize);
  let n = Meta::str_len(name);
  Floor::store::<Int>(Floor::address_at(head, 12::usize), 7);
  Floor::store::<Int>(Floor::address_at(head, 13::usize), actor_id);
  Floor::store::<Int>(Floor::address_at(head, 17::usize), n);
  Meta::append_str(head, 21, name);
  Floor::store::<Int>(Floor::address_at(head, 4048::usize), n);
  Floor::store::<Int>(Floor::address_at(head, 4056::usize), actor_id);
  arm(head, entry_region);
  Meta::test_started(actor_id, name);
  // The body dispatch: one indirect call through `behavior`, the compiled test
  // body's address (the emitted entry took it with `FuncAddr`). Every
  // `Assert::check` inside the body reaches `Assert::soft_check`, which sets
  // this test's failed flag through the cell — so the flag read below is the
  // body's own verdict, not a default.
  Floor::call_indirect(behavior);
  let failed = Floor::load::<Int>(Floor::address_at(head, 4064::usize));
  verdict(head, actor_id, name, failed);
  disarm();
  Alloc::os_release(head);
  Alloc::os_release(entry_region);
  failed
}

// The verdict emit: a clear failed flag is `TestPassed`; a set one ships the
// accumulated `TestFailed` record. Returns a dummy `0` (the bootstrap's
// value-position `match` shape — the caller discards it).
fn verdict(head: Region, actor_id: Int, name: String, failed: Int) -> Int {
  match failed == 0 {
    true  -> emit_passed(actor_id, name)
    false -> emit_failed(head)
  }
}

// The passing exit's event: `TestPassed` (wire tag 6) with the real name.
fn emit_passed(actor_id: Int, name: String) -> Int {
  Meta::test_passed(actor_id, name);
  0
}

// The failing exit's event: finish the `TestFailed` record head (body length
// = 13 + name + entries, then the MA3b verdict-time timestamp at 4, then the
// failed count at its wire slot — the length store's spill over bytes 4..8
// is overwritten by the timestamp; the count store's spill stays outside the
// shipped window) and append head + entries to the
// stream as two ordered writes on the one O_APPEND fd, closed after both
// (MA1.0 — `Floor::close`(3), the same per-emit fd discipline as `Meta.ck`).
fn emit_failed(head: Region) -> Int {
  let n = Floor::load::<Int>(Floor::address_at(head, 4048::usize));
  let cursor = Floor::load::<Int>(Floor::address_at(head, 4072::usize));
  let count = Floor::load::<Int>(Floor::address_at(head, 4088::usize));
  Floor::store::<Int>(Floor::address_at(head, 0::usize), (13 + n) + cursor);
  Floor::store::<Int>(Floor::address_at(head, 4::usize), Time::now());
  Floor::store::<Int>(Floor::address_at(head, 21::usize + n::usize), count);
  let fd = Floor::openat(-100, "meta.stream\0"::String, 1089, 420);
  Floor::write_bytes(fd, head, 25 + n);
  Floor::write_bytes(fd, entries(), cursor);
  Floor::close(fd);
  0
}

// Store the two per-test Regions into the test cell (pass-lowered to two
// `ck_test_cell` field stores — each field holds a WHOLE `Region`, so the
// cell's size is the Σ over its fields, never a hand-written footprint;
// owner ruling #25, ck_lower::test_cell).
fn arm(head: Region, entry_region: Region) -> Unit = intrinsic

// Read the running test's head region back from the cell (pass-lowered to a
// cell-word load).
fn head() -> Region = intrinsic

// Read the running test's entries region back from the cell (pass-lowered to
// a cell-word load).
fn entries() -> Region = intrinsic

// Clear both test-cell words (pass-lowered to two zero stores) — the regions
// are about to be released.
fn disarm() -> Unit = intrinsic
