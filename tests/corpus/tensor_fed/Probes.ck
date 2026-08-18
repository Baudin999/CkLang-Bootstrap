// Probes — the CkLang-native `test fn` surface of the federation stone: the PURE
// halves of Federated Averaging, asserted through CkLang's own testing library
// (`Assert`, the dogfood_tests pattern). The merge algebra (the signed / odd-sum
// floor of `(a+b)>>1`), the by-hand shard trajectories, the composition-exactness
// identity at the chosen constants, the post-merge convergence replayed as a pure
// scalar fold, and the verdict atoms — every scalar law the Region kernels in
// Main.ck wrap. Every test below PASSES.
//
// THE MEMORY WALL (debt #57). A `test fn` body cannot acquire or touch memory,
// and the wall follows the CALL GRAPH: a test fn calling any helper whose body
// loads/stores walls the same (`codegen failed: unsupported Floor IR form`). So
// Main's Region kernels — `local_step`, `run_pipeline`, `word_eq` — are
// unreachable here; they are eval'd under `fn main`. What a `test fn` CAN hold and
// IS proved below: the PURE cores those kernels delegate to — `merge2`,
// `shard_step`, `union_step`, `total_loss`, and `req`/`first`/`differ` — all
// no-memory, all cross-called from Main. The scalar `shard_step`/`union_step`
// carry out the IDENTICAL arithmetic the four-kernel Region recipe does per lane,
// so replaying them here proves the merged / centralized / post-merge numbers the
// stone emits over regions.
//
// NO NEW WALL was hit authoring these — the pure scalar surface (including the
// signed right shift `>>` in `merge2`/`union_step`, verified to floor toward −∞ on
// negatives) lowers green under `ckc test` on the workspace build.

mod Probes

// ── The merge algebra: (a + b) >> 1, the K = 2 FedAvg average ──

// The merge averages two weights via one ARITHMETIC right shift. On an EVEN sum
// it is exact; on an ODD sum it floors toward −∞ (rounds DOWN, not toward zero);
// on a NEGATIVE odd sum the floor moves AWAY from zero. This is the exactness the
// composition claim rides — and the truncation it is honest about.
test fn merge_is_the_floored_average() effect Assert {
  Assert::equal(Fed::merge2(4, 36), 20, "the stone's merge: (4 + 36) >> 1 = 20 (even sum, exact)");
  Assert::equal(Fed::merge2(0, 0), 0, "the merge of two zeros is zero");
  Assert::equal(Fed::merge2(10, 10), 10, "the merge of equal weights is that weight");
  Assert::equal(Fed::merge2(3, 4), 3, "an ODD sum floors DOWN: (7) >> 1 = 3, not 3.5");
  Assert::equal(Fed::merge2(5, 4), 4, "another odd sum: (9) >> 1 = 4");
}

// The signed floor of the merge: a negative odd sum rounds toward −∞ (away from
// zero), NOT toward zero — the same arithmetic-shift law tensor_train's final
// step relies on. Documented so the exactness scope is never oversold.
test fn merge_floors_toward_negative_infinity() effect Assert {
  Assert::equal(Fed::merge2(0 - 3, 0 - 4), 0 - 4, "(−7) >> 1 = −4 (floor toward −∞, not −3)");
  Assert::equal(Fed::merge2(0 - 3, 0 - 3), 0 - 3, "(−6) >> 1 = −3 (even negative sum, exact)");
  Assert::equal(Fed::merge2(0 - 1, 0), 0 - 1, "(−1) >> 1 = −1 (the smallest negative floors to −1)");
}

// ── The shard trajectories, by hand ──

// One local step drives each heterogeneous shard off W = 0 by its own effective
// step (dw scales with x²): shard A (x=1) to 4, shard B (x=3) to 36 — the exact
// by-hand values Main.ck's header derives, and the values it trains over regions.
test fn shard_trajectories_after_one_step() effect Assert {
  Assert::equal(Fed::shard_step(0, 1, 32, 4), 4, "shard A: W 0 → 4 (dw = −64, −64>>4 = −4)");
  Assert::equal(Fed::shard_step(0, 3, 96, 4), 36, "shard B: W 0 → 36 (dw = −576, −576>>4 = −36)");
  Assert::equal(Fed::shard_step(0, 1, 32, 4) < 32, true, "shard A stops PRE-convergence (4 < 32)");
  Assert::equal(Fed::shard_step(0, 3, 96, 4) < 32, false, "shard B is past 32 after one step (36) — not yet converged either");
}

// The shards GENUINELY differ at merge time, and neither is the optimum 32 — so
// the composition claim is not vacuous (it compares two truly different weights).
test fn shards_genuinely_differ_pre_merge() effect Assert {
  let wA: Int = Fed::shard_step(0, 1, 32, 4);
  let wB: Int = Fed::shard_step(0, 3, 96, 4);
  Assert::equal(Fed::differ(wA, wB, 12), 0, "wA (4) and wB (36) differ — the shards are heterogeneous");
  Assert::equal(Fed::differ(wA, 32, 99), 0, "wA (4) is not the optimum 32");
  Assert::equal(Fed::differ(wB, 32, 99), 0, "wB (36) is not the optimum 32");
}

// ── Composition-exactness (FED-1): the linear-regime identity ──

// The FedAvg merge of the two one-step shards BIT-EQUALS the centralized single
// union step from the shared start — two different computations, the same bits.
// This is the linear-regime, K = 1 identity `(b_A + b_B)/2 = centralized@half-rate`.
test fn composition_exactness_holds_at_the_constants() effect Assert {
  let wA: Int = Fed::shard_step(0, 1, 32, 4);
  let wB: Int = Fed::shard_step(0, 3, 96, 4);
  let merged: Int = Fed::merge2(wA, wB);
  let cen: Int = Fed::union_step(0, 1, 32, 3, 96, 5);
  Assert::equal(merged, 20, "the FedAvg merge is 20");
  Assert::equal(cen, 20, "the centralized single step is 20");
  Assert::equal(merged, cen, "COMPOSITION-EXACTNESS: merged == centralized, to the bit (FED-1)");
}

// The centralized step's learning-rate shift is the shards' shift PLUS ONE — the
// extra halving the K = 2 average applies. At shift 4 (no extra halving) the
// centralized step would be TWICE as large and the identity would fail; the +1 is
// exactly the average's factor of two.
test fn centralized_shift_is_shards_shift_plus_one() effect Assert {
  Assert::equal(Fed::union_step(0, 1, 32, 3, 96, 5), 20, "union step at shift 5 (= 4 + 1) matches the merge");
  Assert::equal(Fed::union_step(0, 1, 32, 3, 96, 4), 40, "at shift 4 the centralized step is 40 — twice the merge (the identity needs +1)");
}

// ── Post-merge convergence (FED-2): the merge did not poison the optimum ──

// Continuing from the merged weight with the union step converges to W = 32
// EXACTLY in three steps — the by-hand trajectory 20 → 28 → 31 → 32 — and the
// two-sample total loss at the optimum is 0. The merge landed on a point the
// shared optimum is reachable from.
test fn post_merge_converges_to_the_optimum() effect Assert {
  let w0: Int = 20;
  let w1: Int = Fed::union_step(w0, 1, 32, 3, 96, 5);
  let w2: Int = Fed::union_step(w1, 1, 32, 3, 96, 5);
  let w3: Int = Fed::union_step(w2, 1, 32, 3, 96, 5);
  Assert::equal(w1, 28, "post-merge step 1: 20 → 28");
  Assert::equal(w2, 31, "post-merge step 2: 28 → 31");
  Assert::equal(w3, 32, "post-merge step 3: 31 → 32 — the shared optimum, exactly");
  Assert::equal(Fed::union_step(w3, 1, 32, 3, 96, 5), 32, "the optimum is a fixed point (32 → 32)");
  Assert::equal(Fed::total_loss(32, 1, 32, 3, 96), 0, "total loss at W = 32 is 0 — both samples predicted exactly");
}

// The total loss is strictly positive away from the optimum and zero only at it —
// so the convergence-to-32 above is a genuine descent, not a stalled miss.
test fn total_loss_is_zero_only_at_the_optimum() effect Assert {
  Assert::equal(Fed::total_loss(20, 1, 32, 3, 96) > 0, true, "at the merged weight 20 the total loss is positive");
  Assert::equal(Fed::total_loss(31, 1, 32, 3, 96) > 0, true, "one step short (31) the loss is still positive");
  Assert::equal(Fed::total_loss(32, 1, 32, 3, 96), 0, "only at W = 32 is the total loss exactly 0");
}

// ── The verdict / DV-4 fold atoms ──

// `req`/`first`/`differ`: the exit-code chain's building blocks. `req` names a
// failing equality, `differ` names a failing DIFFERENCE, `first` keeps the
// earliest failure. Proved over pure scalars, the shape Main folds to its exit.
test fn verdict_atoms_name_the_first_failure() effect Assert {
  Assert::equal(Fed::req(true, 15), 0, "a satisfied requirement contributes zero");
  Assert::equal(Fed::req(false, 15), 15, "an unsatisfied requirement surfaces its code (composition-exactness = 15)");
  Assert::equal(Fed::differ(4, 36, 12), 0, "differ is zero when the values differ");
  Assert::equal(Fed::differ(20, 20, 12), 12, "differ surfaces its code when the values are equal");
  Assert::equal(Fed::first(0, 15), 15, "the first failure is adopted");
  Assert::equal(Fed::first(13, 15), 13, "an earlier failure is NOT overwritten by a later one");
}

// The DV-4 fold, simulated over scalar per-word diffs: 0 for a bit-identical
// replica, non-zero for a divergent one; folding with `first` gives 0 iff EVERY
// word matched — composition determinism == 0. (The real fold loads regions and so
// is not test-reachable; its arithmetic shape is proved here.)
test fn dv4_fold_is_zero_iff_replicas_match() effect Assert {
  let allmatch: Int = Fed::first(0, Fed::first(0, 0));
  Assert::equal(allmatch, 0, "both replicas bit-identical across every word → DV-4 == 0");
  let onediverges: Int = Fed::first(0, Fed::first(1, 0));
  Assert::equal(onediverges > 0, true, "a single divergent word makes DV-4 non-zero");
  Assert::equal(Fed::req(onediverges == 0, 17), 17, "the non-zero DV-4 surfaces the check's code 17");
}
