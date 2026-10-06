// Probes — the CkLang-native `test fn` surface of the drag-race stone: the PURE
// cores of the three metrics, asserted through CkLang's own testing library
// (`Assert`, the dogfood_tests pattern). The op-count ARITHMETIC (CCR), the
// statm digit-accumulate STEP (MSR), and the replica-equality FOLD over scalars
// (DV) — every scalar law the memory kernels in Main.ck wrap. Every test PASSES.
//
// THE MEMORY WALL (debt #57). A `test fn` body cannot acquire or touch memory,
// and the wall follows the CALL GRAPH: a test fn calling any helper whose body
// loads/stores walls the same (`codegen failed: unsupported Floor IR form`). So
// Main's Region kernels — `run_replica`, `train_step`, `word_eq`,
// `sample_resident`, `msr_run` — are unreachable here; they are eval'd under
// `fn main`. What a `test fn` CAN hold and IS proved below: the PURE fns those
// kernels delegate to — `accum_digit` (the parser's inner step), `derived_ops` /
// `ops_per_step` / `iters_c` / `replicas_c` (the static op arithmetic), and
// `req` / `first` (the verdict/DV fold) — all no-memory, all cross-called from
// Main. The statm PARSER itself takes a Region, so it is NOT test-fn-reachable;
// its pure digit STEP is what we pin, per the owner's protocol.

mod Probes

// ── CCR: the op count is STATIC, provable arithmetic ──

// The op total is `ops_per_step × iters × replicas` in closed form — the primes
// discipline (the bound is exact arithmetic, never a profiler's guess). One op is
// one Tensor Region-kernel invocation (dot, sse, backward_dot, sgd_update).
test fn op_count_is_static_arithmetic() effect Assert {
  Assert::equal(Race::ops_per_step(), 4, "four Region kernels per training step");
  Assert::equal(Race::iters_c(), 8, "eight training iterations per replica (two past convergence)");
  Assert::equal(Race::replicas_c(), 10, "ten independent replicas race in one process");
  Assert::equal(Race::derived_ops(), 320, "total ops = 4 × 8 × 10 = 320, the constant Main asserts the dynamic count against");
  Assert::equal(Race::derived_ops(), (Race::ops_per_step() * Race::iters_c()) * Race::replicas_c(), "the derived constant IS the product of its three factors");
}

// The per-replica op subtotal and the whole race's, related by the replica count
// — the accounting composes, so a change in any factor is provable in isolation.
test fn op_count_composes_per_replica() effect Assert {
  Assert::equal(Race::ops_per_step() * Race::iters_c(), 32, "one replica runs 32 Region-kernel ops (4 × 8)");
  Assert::equal(32 * Race::replicas_c(), Race::derived_ops(), "the race total is the per-replica subtotal times the replica count");
}

// ── MSR: the digit-accumulate step (the statm parser's pure inner law) ──

// `acc*10 + (byte − 48)` folds one ASCII decimal byte into the accumulator — no
// `/`, no `%` (debt #51). The statm parser walks a Region (not test-reachable),
// but its per-byte STEP is pure and pinned here: replay "1234" from the ASCII
// bytes 49,50,51,52 to prove the accumulate builds the decimal value.
test fn digit_accumulate_builds_decimal() effect Assert {
  Assert::equal(Race::accum_digit(0, 49), 1, "the first digit '1' (ASCII 49) seeds acc = 1");
  Assert::equal(Race::accum_digit(1, 50), 12, "'2' shifts and adds: 1·10 + 2 = 12");
  Assert::equal(Race::accum_digit(12, 51), 123, "'3': 12·10 + 3 = 123");
  Assert::equal(Race::accum_digit(123, 52), 1234, "'4': 123·10 + 4 = 1234 — the full field parsed");
  Assert::equal(Race::accum_digit(0, 48), 0, "'0' (ASCII 48) accumulates zero");
  Assert::equal(Race::accum_digit(7, 48), 70, "a trailing '0' scales the accumulator by ten");
}

// The step is a pure fold: threading a byte sequence through it left-to-right
// reconstructs the number, exactly as `sample_resident`'s loop does over the
// statm bytes. Replays "70" (the resident-pages field shape) from bytes.
test fn digit_accumulate_is_a_left_fold() effect Assert {
  let a0: Int = 0;
  let a1: Int = Race::accum_digit(a0, 55); // '7'
  let a2: Int = Race::accum_digit(a1, 48); // '0'
  Assert::equal(a2, 70, "folding '7' then '0' rebuilds 70 — a plausible resident-pages reading");
}

// ── DV: the verdict/fold logic over scalars ──

// `req(ok, code)`: 0 when the requirement holds, else the check's code — the
// atom of both the DV per-word check and the final verdict fold.
test fn req_names_the_failing_check() effect Assert {
  Assert::equal(Race::req(true, 13), 0, "a satisfied requirement contributes zero");
  Assert::equal(Race::req(false, 13), 13, "an unsatisfied requirement surfaces its own code");
  Assert::equal(Race::req(1024 == 1024, 12), 0, "req over a true comparison is zero");
  Assert::equal(Race::req(31 == 32, 10), 10, "req over a false comparison names the check");
}

// `first(sofar, next)`: first-failure-wins — keep an earlier non-zero code, else
// take the next. This is the fold both `dv_check` (over replicas) and the final
// verdict use; here it is proved over pure scalars.
test fn first_failure_wins_the_fold() effect Assert {
  Assert::equal(Race::first(0, 0), 0, "all-clear stays clear");
  Assert::equal(Race::first(0, 15), 15, "the first failure is adopted");
  Assert::equal(Race::first(13, 15), 13, "an earlier failure is NOT overwritten by a later one");
  Assert::equal(Race::first(Race::first(0, 0), 16), 16, "a clean prefix lets a later failure through");
  Assert::equal(Race::first(Race::first(0, 14), 16), 14, "the earliest failure in a chain wins");
}

// The DV fold, simulated over scalar per-word diffs: replica_matches yields 0 for
// a bit-identical replica and a non-zero for a divergent one; folding those with
// `first` gives 0 iff EVERY replica matched. A zero fold is Deterministic
// Variance == 0 — the integrity verdict. (The real fold loads regions and so is
// not test-reachable; its arithmetic shape is proved here.)
test fn dv_fold_is_zero_iff_all_replicas_match() effect Assert {
  // Nine matching replicas: every per-replica diff is 0 → fold 0.
  let allmatch: Int = Race::first(Race::first(Race::first(0, 0), 0), 0);
  Assert::equal(allmatch, 0, "all replicas bit-identical → DV == 0");
  // One divergent replica (diff 1) anywhere fails the fold.
  let onediverges: Int = Race::first(Race::first(Race::first(0, 0), 1), 0);
  Assert::equal(onediverges > 0, true, "a single divergent replica makes DV non-zero");
  Assert::equal(Race::req(onediverges == 0, 13), 13, "the non-zero DV surfaces the DV check's code 13");
}
