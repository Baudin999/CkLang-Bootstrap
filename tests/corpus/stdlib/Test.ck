// Test — impl: the test floor in CkLang (FS-test): one supervised, sequential
// run per `test fn` — `TestStarted` with the REAL name, the body dispatch, and
// the verdict the run's aggregator emits off the observations the body's own
// asserts made. Public surface + prose in Test.ckh. `TestBootstrap.ck` boots
// the run; the emitted test entry calls `run_one` once per discovered
// `test fn`, in declaration order, with sequential actor ids (1, 2, …).
//
// A test emits NO actor-lifecycle or arena events beyond the run's own boot —
// `TestStarted` · per-assert `AssertEvaluated` · `TestPassed`|`TestFailed`, the
// same triad the libc `ck_rt_run_test` shipped, so the freestanding stream is
// shape-identical.
//
// THE BODY DISPATCH is one `Floor::call_indirect(behavior)` — the floor's
// control machine-op, one Cranelift `call_indirect` under that leaf's own
// declared `() -> ()` signature. `behavior` is the compiled body's address,
// taken by the emitted entry with `FuncAddr` and passed in as an `Address`;
// nothing in the CkLang surface can produce one (LC8 closure conversion is
// where the surface gets function values).
//
// THE VERDICT STATE IS AN ACTOR'S, NOT A CELL'S (slice 3d, 2026-08-14). This
// page used to arm two per-test `Region`s into the ambient two-`Region`
// `ck_test_cell` through four `= intrinsic` special forms
// (`arm`/`head`/`entries`/`disarm`) — the whole condemned-compound allow-list —
// because `Assert::soft_check` runs at arbitrary call sites with a fixed
// signature and the per-test state could not be threaded. It is not threaded
// now either: it is REACHED, because a declared instance's location is a
// compile-time fact (owner ruling #43). `Verdict::opened` / `closed` are
// ordinary provider operations on the run's `AssertActor` instance, and so is
// the sink's `Verdict::observe` ten frames deep inside the body. The four forms
// are DELETED; nothing here may become a fifth.
//
// THE TWO REGIONS ARE ACQUIRED AND RELEASED HERE, in the one frame that owns
// them: the aggregator writes into them, this fn hands them back — one owner
// per region, and the condemned-allocation inventory is unmoved by the slice.
// Honest bounds, declared: a test name longer than ~4000 bytes, or failed
// entries past the 4096-byte entries region, would overrun the fixed regions
// (the bounded-everything bootstrap shape — growth is a later slice); the
// corpus is orders of magnitude below both.

mod Test

// Run one `test fn` as a supervised sequential test: acquire the per-test
// regions, open the test on the run's aggregator, emit `TestStarted` (real
// name), dispatch the compiled body through its address, and close the test —
// which emits the verdict off the observations the body's own asserts made and
// hands back that test's flag (0 passed / 1 failed).
fn run_one(actor_id: Int, name: String, behavior: Address) -> Int effect Verdict {
  let head = Alloc::os_acquire(4096::usize);
  let entry_region = Alloc::os_acquire(4096::usize);
  Verdict::opened(actor_id, entry_region);
  Meta::test_started(actor_id, name);
  // The body dispatch: one indirect call through `behavior`, the compiled test
  // body's address (the emitted entry took it with `FuncAddr`). Every
  // `Assert::check` inside the body reaches `Assert::soft_check`, which sends
  // the observation to the aggregator this call just opened — so the verdict
  // below is the body's own, not a default.
  Floor::call_indirect(behavior);
  let failed = Verdict::closed(actor_id, name, head);
  Alloc::os_release(head);
  Alloc::os_release(entry_region);
  failed
}
