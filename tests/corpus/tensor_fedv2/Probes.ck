// Probes — the CkLang-native `test fn` surface of the tensor_fedv2 stone, in two
// halves. HALF ONE: the PURE logic — the verdict fold (submitted vs replayed as a
// scalar compare), both honest shards' trajectories (and both Byzantine shards'
// declared-work replays) as scalar `train_n` folds, the merge arithmetic (the
// verified `(a+b)>>1` vs the naive `(a+b+c+d)>>2` and their divergence), the union
// step + total loss as pure folds, and the verdict atoms. HALF TWO: the MEMORY
// kernel — `run_federation` read back via the public `Fv2` module: the replay-check
// law on an honest shard (submitted ≡ replayed), both Byzantine detections (each for
// its own reason), the verified merge + post-merge convergence, and the DV replay.
// Every test PASSES.
//
// THE PER-MODULE MEMORY WALL (plan_training.md §6.5). A `test fn` may
// `os_acquire`/`Floor::store` directly and may call a CROSS-MODULE kernel that
// loads/stores (`Fv2::run_federation`) — that LOWERS and runs green. What still walls
// is a `Floor::load` emitted in THIS module; so every region READ routes through
// `Fv2::lane` (one module boundary away). NO new intrinsic, NO floor change, NO
// `/`/exp/float — pure CkLang.

mod Probes

// ── HALF ONE: the pure logic (no memory) ─────────────────────────────────────

// The honest shards' trajectories AND the Byzantine shards' DECLARED-work replays
// as scalar `train_n` folds — the exact by-hand finals Fv2.ckh derives. Honest s0
// (x=1,t=32,1 step) → 4; honest s1 (x=3,t=96,1 step) → 36; s2's declared work
// (x=2,t=64,2 steps) replays to 24; s3's DECLARED work (x=1,t=32,1 step) replays to 4.
test fn shard_trajectories_as_folds() effect Assert {
  Assert::equal(Fv2::train_n(0, 1, 32, 1::usize, 4), 4, "shard 0 (honest): 0 → 4 (dw −64, −64>>4 = −4)");
  Assert::equal(Fv2::train_n(0, 3, 96, 1::usize, 4), 36, "shard 1 (honest): 0 → 36 (dw −576, −576>>4 = −36)");
  Assert::equal(Fv2::train_n(0, 2, 64, 2::usize, 4), 24, "shard 2 declared (2 steps): 0 → 16 → 24");
  Assert::equal(Fv2::train_n(0, 1, 32, 1::usize, 4), 4, "shard 3 DECLARED (1 step) replays to 4");
  Assert::equal(Fv2::train_n(0, 1, 32, 2::usize, 4), 8, "shard 3 ACTUAL (2 steps): 0 → 4 → 8 (the steps-lie submission)");
}

// The two honest shards genuinely differ and neither is the optimum 32 — so the
// verified merge is not vacuous (it averages two truly different weights).
test fn honest_shards_genuinely_differ() effect Assert {
  let w0: Int = Fv2::train_n(0, 1, 32, 1::usize, 4);
  let w1: Int = Fv2::train_n(0, 3, 96, 1::usize, 4);
  Assert::equal(Fv2::differ(w0, w1, 16), 0, "w0 (4) and w1 (36) differ — heterogeneous shards");
  Assert::equal(Fv2::differ(w0, 32, 99), 0, "w0 (4) is not the optimum 32");
  Assert::equal(Fv2::differ(w1, 32, 99), 0, "w1 (36) is not the optimum 32");
}

// THE REPLAY-CHECK VERDICT: 1 when submitted bit-equals the replay of declared work
// (VERIFIED — honest), 0 when it does not (Byzantine, caught by proof). Both
// Byzantine failure modes: s2's wrong weights (28 vs replayed 24), s3's steps-lie
// (submitted 8 vs the declared-1-step replay 4).
test fn verdict_pass_and_both_byzantine_fails() effect Assert {
  Assert::equal(Fv2::verdict(4, 4), 1, "shard 0 honest: 4 == 4 → PASS (1)");
  Assert::equal(Fv2::verdict(36, 36), 1, "shard 1 honest: 36 == 36 → PASS (1)");
  Assert::equal(Fv2::verdict(28, 24), 0, "shard 2 wrong-weights: submitted 28 != replayed 24 → FAIL (0)");
  Assert::equal(Fv2::verdict(8, 4), 0, "shard 3 steps-lie: submitted 8 != declared-replay 4 → FAIL (0)");
}

// The merge arithmetic: the VERIFIED merge over the two honest shards is the K = 2
// tensor_fed law `(4+36)>>1 = 20`; the NAIVE merge over ALL four submissions is
// `(4+36+28+8)>>2 = 76>>2 = 19` — a DIFFERENT value, polluted by the corrupted 28/8.
test fn verified_vs_naive_merge_diverge() effect Assert {
  Assert::equal(Fv2::merge2(4, 36), 20, "verified merge (two honest): (4+36)>>1 = 20");
  Assert::equal(Fv2::merge4(4, 36, 28, 8), 19, "naive merge (all four): (4+36+28+8)>>2 = 76>>2 = 19");
  Assert::equal(Fv2::differ(Fv2::merge4(4, 36, 28, 8), Fv2::merge2(4, 36), 27), 0, "naive (19) != verified (20) — the statistics-risk divergence");
  Assert::equal(Fv2::differ(Fv2::merge2(4, 36), 32, 25), 0, "the verified merge (20) is pre-convergence (!= 32)");
}

// The corrupt submissions sit INSIDE the honest range [4,36] — plausibility checks
// could not catch them. Sorted [4, 8, 28, 36]: the EXTREMES (4, 36) are HONEST, the
// INTERIOR (8, 28) is BYZANTINE — outlier-trimming would keep exactly the wrong ones.
test fn corruptions_hide_inside_the_honest_range() effect Assert {
  Assert::equal(28 > 4, true, "shard 2's 28 is above the honest low 4");
  Assert::equal(28 < 36, true, "shard 2's 28 is below the honest high 36 — inside the range");
  Assert::equal(8 > 4, true, "shard 3's 8 is above the honest low 4");
  Assert::equal(8 < 36, true, "shard 3's 8 is below the honest high 36 — inside the range");
}

// FED-6 · THE SORTING NETWORK: the fixed K = 4 compare-swap network sorts the four
// submissions [4,36,28,8] ascending to [4,8,28,36]. The compare-swap atoms min2/max2
// and every sorted position, hand-checked. The HONEST 4/36 are the extremes, the
// BYZANTINE 8/28 the interior — the geometry that defeats statistics.
test fn sorting_network_orders_the_submissions() effect Assert {
  Assert::equal(Fv2::min2(4, 36), 4, "min2 keeps the smaller");
  Assert::equal(Fv2::max2(4, 36), 36, "max2 keeps the larger");
  Assert::equal(Fv2::sorted_0(4, 36, 28, 8), 4, "sorted[0] = 4 (the minimum; honest extreme)");
  Assert::equal(Fv2::sorted_1(4, 36, 28, 8), 8, "sorted[1] = 8 (lower interior; Byzantine)");
  Assert::equal(Fv2::sorted_2(4, 36, 28, 8), 28, "sorted[2] = 28 (upper interior; Byzantine)");
  Assert::equal(Fv2::sorted_3(4, 36, 28, 8), 36, "sorted[3] = 36 (the maximum; honest extreme)");
  Assert::equal(Fv2::sorted_0(4, 36, 28, 8) < Fv2::sorted_1(4, 36, 28, 8), true, "sorted ascending: [0] < [1]");
  Assert::equal(Fv2::sorted_2(4, 36, 28, 8) < Fv2::sorted_3(4, 36, 28, 8), true, "sorted ascending: [2] < [3]");
}

// FED-6 · THE TRIMMED MEAN AND MEDIAN (statistical negative controls): dropping the
// min and max keeps the interior two {8,28} — EXACTLY the Byzantine pair — so both the
// trimmed mean and the median (even K, same middle-two average) are (8+28)>>1 = 18,
// computed on corrupted data alone, and DIFFERENT from the verified merge 20.
test fn trimmed_mean_and_median_land_on_the_byzantine_pair() effect Assert {
  Assert::equal(Fv2::trimmed_mean(4, 36, 28, 8), 18, "trimmed mean drops 4/36, averages {8,28}: (8+28)>>1 = 18");
  Assert::equal(Fv2::median4(4, 36, 28, 8), 18, "median (even K) = middle-two average = 18");
  Assert::equal(Fv2::trimmed_mean(4, 36, 28, 8), Fv2::median4(4, 36, 28, 8), "at K=4 median == trimmed mean");
  Assert::equal(Fv2::differ(Fv2::trimmed_mean(4, 36, 28, 8), Fv2::merge2(4, 36), 36), 0, "trimmed 18 != verified merge 20");
}

// FED-6 · THE DAMNING CROSS-CHECK: the trim's ACCEPTED set (the interior two) is
// exactly the Byzantine pair, its REJECTED set (the two extremes) exactly the honest
// pair — proven by summing the REPLAY verdicts. Submissions [4,36,28,8] with verdicts
// [1,1,0,0]: accepted verdict-sum = 0 (both Byzantine), rejected verdict-sum = 2 (both
// honest). Statistics kept exactly the shards verification rejected.
test fn trim_acceptance_is_inverted_vs_verification() effect Assert {
  Assert::equal(Fv2::interior(28, 4, 36), 1, "28 is interior (accepted by trim)");
  Assert::equal(Fv2::interior(8, 4, 36), 1, "8 is interior (accepted by trim)");
  Assert::equal(Fv2::interior(4, 4, 36), 0, "4 is an extreme (rejected by trim)");
  Assert::equal(Fv2::interior(36, 4, 36), 0, "36 is an extreme (rejected by trim)");
  Assert::equal(Fv2::trim_accepted_vsum(4, 36, 28, 8, 1, 1, 0, 0), 0, "trim ACCEPTED verdict-sum = 0 — both are Byzantine");
  Assert::equal(Fv2::trim_rejected_vsum(4, 36, 28, 8, 1, 1, 0, 0), 2, "trim REJECTED verdict-sum = 2 — both are honest");
}

// FED-6 · THE FIRST-STEP DIVERGENCE: one union step from the trimmed 18 lands on 27,
// from the verified 20 on 28 — 27 != 28, the crisp bit-witness that the statistical
// merge starts from corrupted data. HONESTLY, with this tiny model 18 also recovers
// to 32 (18 → 27 → 31 → 32), so the claim is acceptance-of-corrupted-inputs, not
// unrecoverability.
test fn statistical_and_verified_merges_diverge_at_step_one() effect Assert {
  Assert::equal(Fv2::union_step(18, 1, 32, 3, 96, 5), 27, "one union step from the trimmed 18 → 27");
  Assert::equal(Fv2::union_step(20, 1, 32, 3, 96, 5), 28, "one union step from the verified 20 → 28");
  Assert::equal(Fv2::differ(Fv2::union_step(18, 1, 32, 3, 96, 5), Fv2::union_step(20, 1, 32, 3, 96, 5), 37), 0, "27 != 28 — the first-step divergence");
  Assert::equal(Fv2::union_step(Fv2::union_step(Fv2::union_step(18, 1, 32, 3, 96, 5), 1, 32, 3, 96, 5), 1, 32, 3, 96, 5), 32, "18 also recovers to 32 (18 → 27 → 31 → 32) — recoverable, but corrupted-input still merged");
}

// Post-merge convergence as a pure scalar fold: continuing UNION training (both
// honest samples) from the verified merge 20 lands on the optimum 32 in three steps
// (20 → 28 → 31 → 32), and the two-sample total loss at 32 is 0 — the federation
// survived. Reuses the tensor_fed FED-2 shape.
test fn post_merge_converges_after_exclusion() effect Assert {
  let w1: Int = Fv2::union_step(20, 1, 32, 3, 96, 5);
  let w2: Int = Fv2::union_step(w1, 1, 32, 3, 96, 5);
  let w3: Int = Fv2::union_step(w2, 1, 32, 3, 96, 5);
  Assert::equal(w1, 28, "post-merge step 1: 20 → 28");
  Assert::equal(w2, 31, "post-merge step 2: 28 → 31");
  Assert::equal(w3, 32, "post-merge step 3: 31 → 32 — the shared optimum");
  Assert::equal(Fv2::union_step(w3, 1, 32, 3, 96, 5), 32, "32 is a fixed point");
  Assert::equal(Fv2::total_loss(32, 1, 32, 3, 96), 0, "total loss at the optimum is 0");
  Assert::equal(Fv2::total_loss(20, 1, 32, 3, 96) > 0, true, "at the merged weight 20 the loss is positive");
}

// The verdict / fold atoms: `bad` names a failing equality, `differ` a failing
// difference, `first` keeps the earliest failure — the exit-code chain's building
// blocks.
test fn verdict_atoms() effect Assert {
  Assert::equal(Fv2::bad(1, 1, 12), 0, "a satisfied equality contributes 0");
  Assert::equal(Fv2::bad(0, 1, 12), 12, "an unsatisfied equality surfaces its code");
  Assert::equal(Fv2::differ(19, 20, 27), 0, "differ is 0 when the values differ");
  Assert::equal(Fv2::differ(20, 20, 27), 27, "differ surfaces its code when equal");
  Assert::equal(Fv2::first(0, 24), 24, "the first failure is adopted");
  Assert::equal(Fv2::first(18, 24), 18, "an earlier failure is not overwritten");
}

// ── HALF TWO: the MEMORY kernel, natively tested ─────────────────────────────

// FED-4 · the replay-check law on an HONEST shard: run the federation, then assert
// shard 0's submitted word bit-EQUALS its replayed word (4 == 4) and its verdict is
// VERIFIED (1) — an honest shard is checkable. Same for shard 1.
test fn replay_check_law_on_honest_shards() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let sub = Alloc::slice(region, 0::usize, 32::usize);
  let rep = Alloc::slice(region, 32::usize, 32::usize);
  let verd = Alloc::slice(region, 64::usize, 32::usize);
  let agg = Alloc::slice(region, 96::usize, 48::usize);
  Fv2::run_federation(sub, rep, verd, agg, 4);
  Assert::equal(Fv2::lane(sub, 0::usize), 4, "shard 0 submitted = 4");
  Assert::equal(Fv2::lane(sub, 0::usize), Fv2::lane(rep, 0::usize), "shard 0 submitted ≡ replayed (bit-equal)");
  Assert::equal(Fv2::lane(verd, 0::usize), 1, "shard 0 verdict = VERIFIED (1)");
  Assert::equal(Fv2::lane(sub, 1::usize), Fv2::lane(rep, 1::usize), "shard 1 submitted ≡ replayed");
  Assert::equal(Fv2::lane(verd, 1::usize), 1, "shard 1 verdict = VERIFIED (1)");
  Alloc::os_release(region);
}

// FED-5 · Byzantine detection, WRONG WEIGHTS: shard 2's submitted (28) does NOT
// bit-equal the replay of its declared 2-step work (24), so its verdict is 0 —
// caught by proof, and 28 is inside the honest range so no statistic could have.
test fn byzantine_wrong_weights_detected() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let sub = Alloc::slice(region, 0::usize, 32::usize);
  let rep = Alloc::slice(region, 32::usize, 32::usize);
  let verd = Alloc::slice(region, 64::usize, 32::usize);
  let agg = Alloc::slice(region, 96::usize, 48::usize);
  Fv2::run_federation(sub, rep, verd, agg, 4);
  Assert::equal(Fv2::lane(rep, 2::usize), 24, "shard 2 declared work replays to 24");
  Assert::equal(Fv2::lane(sub, 2::usize), 28, "shard 2 submitted the corrupted 28 (in [4,36])");
  Assert::equal(Fv2::lane(verd, 2::usize), 0, "shard 2 verdict = BYZANTINE (0) — 28 != 24");
  Alloc::os_release(region);
}

// FED-5 · Byzantine detection, STEPS LIE: shard 3's submitted (8, its true 2-step
// result) does NOT bit-equal the replay of its DECLARED 1-step work (4), so its
// verdict is 0 — a DIFFERENT root than shard 2 (the declared step count is the lie).
test fn byzantine_steps_lie_detected() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let sub = Alloc::slice(region, 0::usize, 32::usize);
  let rep = Alloc::slice(region, 32::usize, 32::usize);
  let verd = Alloc::slice(region, 64::usize, 32::usize);
  let agg = Alloc::slice(region, 96::usize, 48::usize);
  Fv2::run_federation(sub, rep, verd, agg, 4);
  Assert::equal(Fv2::lane(rep, 3::usize), 4, "shard 3 DECLARED (1 step) replays to 4");
  Assert::equal(Fv2::lane(sub, 3::usize), 8, "shard 3 submitted its true 2-step final 8 (in [4,36])");
  Assert::equal(Fv2::lane(verd, 3::usize), 0, "shard 3 verdict = BYZANTINE (0) — 8 != 4 (steps-lie)");
  Alloc::os_release(region);
}

// FED-5 · the verified merge + post-merge survival: over the VERIFIED subset (count
// 2, a power of two) the merge is 20; continuing converges to 32 with total loss 0;
// and the NAIVE merge over all four (19) DIFFERS — the federation survived two
// Byzantine shards by proof, not statistics.
test fn verified_merge_and_survival() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let sub = Alloc::slice(region, 0::usize, 32::usize);
  let rep = Alloc::slice(region, 32::usize, 32::usize);
  let verd = Alloc::slice(region, 64::usize, 32::usize);
  let agg = Alloc::slice(region, 96::usize, 48::usize);
  Fv2::run_federation(sub, rep, verd, agg, 4);
  Assert::equal(Fv2::lane(agg, 0::usize), 2, "verified count = 2 (a power of two)");
  Assert::equal(Fv2::lane(agg, 1::usize), 20, "verified merge = 20 (over the two honest)");
  Assert::equal(Fv2::lane(agg, 2::usize), 19, "naive merge (all four) = 19");
  Assert::equal(Fv2::lane(agg, 3::usize), 32, "post-merge converged to the optimum 32");
  Assert::equal(Fv2::lane(agg, 4::usize), 0, "post-merge total loss = 0 — federation survived");
  Assert::equal(Fv2::lane(agg, 5::usize), 5, "total replay steps = 5 (closed form Σ declared)");
  Alloc::os_release(region);
}

// DV: the whole verifiable federation is a deterministic artifact — run it TWICE
// in-process over separate slices; the submissions, verdicts, and both merges are
// bit-identical.
test fn pipeline_is_deterministic() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let sub1 = Alloc::slice(region, 0::usize, 32::usize);
  let rep1 = Alloc::slice(region, 32::usize, 32::usize);
  let vd1 = Alloc::slice(region, 64::usize, 32::usize);
  let ag1 = Alloc::slice(region, 96::usize, 48::usize);
  let sub2 = Alloc::slice(region, 144::usize, 32::usize);
  let rep2 = Alloc::slice(region, 176::usize, 32::usize);
  let vd2 = Alloc::slice(region, 208::usize, 32::usize);
  let ag2 = Alloc::slice(region, 240::usize, 48::usize);
  Fv2::run_federation(sub1, rep1, vd1, ag1, 4);
  Fv2::run_federation(sub2, rep2, vd2, ag2, 4);
  Assert::equal(Fv2::lane(sub2, 2::usize), Fv2::lane(sub1, 2::usize), "Byzantine submission identical across runs");
  Assert::equal(Fv2::lane(vd2, 3::usize), Fv2::lane(vd1, 3::usize), "verdict identical across runs");
  Assert::equal(Fv2::lane(ag2, 1::usize), Fv2::lane(ag1, 1::usize), "verified merge identical across runs");
  Assert::equal(Fv2::lane(ag2, 3::usize), Fv2::lane(ag1, 3::usize), "post-merge final identical — the pipeline is deterministic");
  Alloc::os_release(region);
}
