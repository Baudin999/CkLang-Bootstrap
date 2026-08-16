// TestBootstrap — the TEST run's entry shell (slice 3d, 2026-08-14).
//
// `Bootstrap.ck` bootstraps a run; this bootstraps a TEST run, and it is the
// same page written for the other entry shape. A test binary is a program
// (owner ruling #41), so it boots the way every program boots: start the root
// Supervisor, execute `Program.ck`'s declared semantics, run the entry, end.
// The test-binary boot is not a compiler feature — it is this file.
//
// THE TWO SITES ARE THE ONES `Bootstrap.ck` WRITES, in the order it writes
// them (`ck_load::desugar::boot`): the root start above the boot, so the root
// is plex field 0 and every declared instance follows it by the one running Σ
// (owner rulings #43/#47). Nothing here is a topology the compiler knows; the
// placement falls out of this page's own text.
//
// WHAT THE ROSTER IS, HERE. `<stdlib>/TestProgram.ck` — the run's own instance
// manifest, in the ordinary `Program.ck` form, read only when a test binary is
// built. It declares the one `AssertActor` instance every test run needs, so
// the boot below starts it BEFORE the first test body can assert, at a
// compiler-computed location, registered under the root. That is what #43
// named: "the test binary gets a boot phase, the Assert instance is rostered
// at a computed location." An app's own `Program.ck` rows follow it, so an app
// under test still boots its own declared instances.
//
// THE TAIL IS THE OTHER HALF. `finish` reads the suite tally out of the
// aggregator's STATE — the number that exists only because every verdict
// aggregated in one instance — and then KILLS it. That kill is owner ruling
// #39's explicit-kill-by-the-run-owner: whoever owns the run kills its
// providers when done. Program exit is the registry emptying (§3a), so without
// it a registered aggregator would keep the run alive; with it the suite ends.
// There is no daemon flag and no stop-on-idle — those are idle-quiescence
// under another name, rejected by name.
//
// WHY TWO FNS RATHER THAN ONE `fn main`. Between them sits the one thing no
// CkLang surface can spell: the address of a compiled `test fn` body. The
// emitted entry takes each body's address with `FuncAddr` — the compiler is
// its only producer, and LC8 closure conversion is where the surface would get
// one — and calls `Test::run_one` per discovered test between these two calls.
// So the boot, the report and the kill are CkLang here, and the only thing
// left on the driver's side is the one node it alone can construct.
//
// The stdlib-only closure supplies no roster, so both sites self-delete and
// this page still compiles alone (`ck_driver::tests::stdlib_faults`).

mod TestBootstrap

// Begin the run: the root of the tree, its own spawn event, then the run's
// declared instances.
//
// THE MIDDLE LINE IS THE ROOT'S `ActorSpawned` (plan_stdlib.md §3, the
// f9c0efbb bill paid). It is written HERE and not in the Supervisor's own
// `spawn` for one machine-checked reason: the generated lifecycle seats a
// receive-less actor's record with `id: 0::usize` and only yields its address
// AFTER `spawn` returns (`ck_settle`), so the root's `spawn` body cannot name
// the buffer it would frame into. `sup.id` IS that address — the degenerate
// mint — and this is the first site that holds it. The same division
// `Bootstrap.ck` already makes for a child's lifecycle events: the page that
// spawned it emits them, before anything else can reach the stream.
fn begin() -> Unit {
  let sup: ActorRef<Supervisor::Supervisor> = Actor::start::<Supervisor::Supervisor>();
  Supervisor::spawned_root(sup.id);
  Program::boot(sup.id);
}

// End the run: read the aggregated tally, kill the aggregator, hand back the
// number of FAILED tests — the suite's exit code.
fn finish() -> Int {
  let failed = Verdict::suite();
  Verdict::halt();
  failed
}
