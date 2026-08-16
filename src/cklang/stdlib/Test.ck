// Test — impl: the test floor in CkLang (FS-test): one supervised, sequential
// run per `test fn` — `TestStarted` with the REAL name, the body dispatch, and
// the verdict the run's aggregator emits off the observations the body's own
// asserts made. Public surface + prose in Test.ckh. `TestBootstrap.ck` boots
// the run; the emitted test entry calls `run_one` once per discovered
// `test fn`, in declaration order, with sequential actor ids (1, 2, …).
//
// A test emits NO actor-lifecycle events — `TestStarted` · per-assert
// `AssertEvaluated` · `TestPassed`|`TestFailed`, the triad
// `ck_driver::harness` reconciles the suite from.
//
// THE BODY DISPATCH is one `Floor::call_indirect(behavior)` — the floor's
// control machine-op, one Cranelift `call_indirect` under that leaf's own
// declared `() -> ()` signature. `behavior` is the compiled body's address,
// taken by the emitted entry with `FuncAddr` and passed in as an `Address`;
// nothing in the CkLang surface can produce one (LC8 closure conversion is
// where the surface gets function values).
//
// THE VERDICT STATE IS AN ACTOR'S, AND SO IS ITS MEMORY (plan_stdlib.md §2.2
// — this root's copy diverges from the bootstrap's, and THIS is the
// divergence). The bootstrap's `run_one` opens each test by acquiring two
// 4096-byte regions and closes it by handing them back: four condemned
// allocation sites, and the file's own doc comment named them an acknowledged
// interim awaiting the design below. The design is here. The verdict state was
// already a declared instance's — `Verdict::opened` / `closed` are ordinary
// provider operations on the run's `AssertActor`, reached because a declared
// instance's location is a compile-time fact (owner ruling #43) — and the two
// regions are now that same instance's DECLARED FIELDS, sized by the record
// fold the compiler computes (docs/sizes.md · "The composition":
// `actor_size = header + sizeof(state)`) and over-written across the strictly
// sequential tests, never freed (AssertActor.ck carries the layout).
//
// So this page owns no memory, and the fn below is the whole of it: three
// calls and a returned flag. The interim is RETIRED on this root — there is
// nothing left here to acquire, and nothing left to release.

mod Test

// Run one `test fn` as a supervised sequential test: open the test on the
// run's aggregator (which clears its counters and emits `TestStarted` with the
// real name), dispatch the compiled body through its address, and close the
// test — which emits the verdict off the observations the body's own asserts
// made and hands back that test's flag (0 passed / 1 failed).
fn run_one(actor_id: Int, name: String, behavior: Address) -> Int {
  Verdict::opened(actor_id, name);
  // The body dispatch: one indirect call through `behavior`, the compiled test
  // body's address (the emitted entry took it with `FuncAddr`). Every
  // `Assert::check` inside the body reaches `Assert::soft_check`, which sends
  // the observation to the aggregator this call just opened — so the verdict
  // below is the body's own, not a default.
  Floor::call_indirect(behavior);
  Verdict::closed(actor_id, name)
}
