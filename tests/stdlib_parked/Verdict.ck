// Verdict — the effect a TEST RUN aggregates its verdicts through (slice 3d,
// 2026-08-14). One page, one effect declaration, the ordinary `mod X` +
// `effect X` shape `Assert.ck` and `Log.ck` already carry.
//
// WHY A SECOND EFFECT, BESIDE `Assert`. They are two different jobs and only
// one of them is spellable in CkLang. `Assert::check` / `Assert::is_true` /
// `Assert::equal` are COMPILER-LOWERED by `OpId`: codegen's assert tier
// evaluates the predicate and materializes the predicate's own SOURCE TEXT,
// which no CkLang surface can produce. What the tier then does with the
// evaluated observation is an ordinary call — and THAT is this effect. So the
// tier stays exactly where it is, and the channel underneath it becomes an
// ordinary provider dispatch to a declared instance (owner rulings #37(b) /
// #43 / #47): `AssertActor.ck` is the sole `provides Verdict` in the closure,
// the stdlib's `instances` declares its one instance, and the generated forwarder
// resolves it from three compile-time facts — the placed root Supervisor's
// cell, this instance's placed field, and its roster position.
//
// That is what retires the ambient test cell. Before this slice the only
// channel from an `Assert::check` at arbitrary depth back to the running
// test's state was `Test.ck`'s two-`Region` `ck_test_cell` and its four
// `= intrinsic` special forms; they were the whole condemned-compound
// allow-list. A declared instance's location is a compile-time fact (#43), so
// the channel is a constant the compiler computed, not a cell a running
// program writes — and the four forms are DELETED (`CONDEMNED_COMPOUNDS` is
// empty).
//
// THE ROSTER IS THE LIFECYCLE. `TestBootstrap.ck` starts the root Supervisor
// and boots this instance before the first test body runs, and kills it after
// the last verdict is read — owner ruling #39's explicit-kill-by-the-run-owner,
// spelled as the ordinary operation `halt` below. There is no daemon flag, no
// stop-on-idle, no refcount.
//
// Effect-operation signatures are not lifted by the type checker yet
// (`ck_types::panic_raise`), so the parameter types below are a manifest
// declaration of intent, not a checked contract. They are written as the ops
// are actually called.

mod Verdict

effect Verdict {
  /// <summary>Open one test: adopt its wire-entry region and its actor id, and clear the per-test counters.</summary>
  /// <param name="actor_id">The running test's meta-stream actor id — the id every observation of this test is reported under.</param>
  /// <param name="entry_region">The region the failed-assert entries are laid down in, acquired by the caller that also releases it (`Test::run_one`).</param>
  fn opened(actor_id: Int, entry_region: Region) -> Unit

  /// <summary>Record one soft-assert observation: emit `AssertEvaluated`, and on failure append its wire-encoded `FailedAssert` entry. NEVER raises — an assert is a non-fatal meta observation.</summary>
  /// <param name="passed">The evaluated predicate as a word: 0 failed, 1 held.</param>
  /// <param name="text">The predicate's own source text, materialized by the assert tier.</param>
  /// <param name="hint">The AI-readable explanation of what the predicate was meant to establish.</param>
  /// <param name="site_file">The call site's file id.</param>
  /// <param name="site_start">The call site's start offset.</param>
  /// <param name="site_end">The call site's end offset.</param>
  fn observe(passed: Int, text: String, hint: String, site_file: Int, site_start: Int, site_end: Int) -> Unit

  /// <summary>Close one test: emit `TestPassed` or the accumulated `TestFailed` record, fold the outcome into the suite tally, release the two regions, and hand back the test's own flag (0 passed / 1 failed).</summary>
  /// <param name="actor_id">The running test's meta-stream actor id.</param>
  /// <param name="name">The test's name, as written.</param>
  /// <param name="head">The region the `TestFailed` record head is built in, acquired by `Test::run_one`.</param>
  fn closed(actor_id: Int, name: String, head: Region) -> Int

  /// <summary>The suite tally: how many tests have FAILED across the whole run. This is the test binary's exit code, and it can only be right if every verdict really did aggregate in one instance's state.</summary>
  fn suite() -> Int

  /// <summary>The run owner's explicit kill (owner ruling #39) — stop the aggregator once its tally has been read. Program exit is the registry emptying, so this is what lets a test binary end.</summary>
  fn halt() -> Unit

  test {
    fn opened(actor_id: Int, entry_region: Region) -> Unit {}
    fn observe(passed: Int, text: String, hint: String, site_file: Int, site_start: Int, site_end: Int) -> Unit {}
    fn closed(actor_id: Int, name: String, head: Region) -> Int {}
    fn suite() -> Int {}
    fn halt() -> Unit {}
  }
}
