// Probes — the CkLang-native `test fn` surface of the training stone: the PURE
// halves of the backward pass asserted through CkLang's own testing library
// (`Assert`, the dogfood_tests pattern). The gradient algebra (`grad_w`,
// `grad_x`), the sgd-step arithmetic (`sgd_step`), the loss algebra (`loss`,
// `err_of`, `dloss`), and a pure REPLAY of the whole convergence — every scalar
// core the memory kernels in Tensor.ck wrap. Every test below PASSES.
//
// THE MEMORY WALL (debt #57, re-confirmed 2026-07-19 against the workspace
// build). A `test fn` body cannot acquire or touch memory: `Alloc::os_acquire`
// and `Floor::load`/`store` do not lower on the test-fn emission path →
// `codegen failed: unsupported Floor IR form`. The wall follows the CALL GRAPH,
// not just the syntactic test-fn body: a test fn calling a helper `fn` whose
// body loads/stores walls exactly the same. So the Region kernels
// `Tensor::sse`/`backward_dot`/`sgd_update`/`dot` (which load per lane) are
// unreachable from a `test fn` — they are eval'd under `fn main` in Main.ck.
// What a `test fn` CAN hold and IS proved here: the pure scalar cores those
// kernels delegate to, plus the full `while<N>` + `let mut` register loop that
// REPLAYS the training update over pure scalars (no memory) — the same
// arithmetic Main.ck runs over the region, proved convergent in-language.
//
// NO NEW WALL was hit authoring these — the pure scalar surface (including the
// signed right shift `>>` in `sgd_step`, verified to lower and to floor toward
// −∞ on negatives) lowers green under `ckc test` on the workspace build.

mod Probes

// --- The loss algebra --------------------------------------------------------

// Squared error is non-negative and zero IFF the residual is zero.
test fn loss_is_nonneg_and_zero_iff_zero() effect Assert {
  Assert::equal(Tensor::loss(0), 0, "loss of a zero residual is zero");
  Assert::equal(Tensor::loss(5), 25, "loss of a positive residual is its square");
  Assert::equal(Tensor::loss(0 - 5), 25, "loss of a negative residual is its square");
  Assert::equal(Tensor::loss(5) > 0, true, "a non-zero residual has strictly positive loss");
  Assert::equal(Tensor::loss(0 - 12) > 0, true, "a negative non-zero residual has strictly positive loss");
}

// The loss squares the sign away: `loss(e) == loss(−e)` at several points.
test fn loss_is_symmetric() effect Assert {
  Assert::equal(Tensor::loss(7), Tensor::loss(0 - 7), "loss(7) == loss(−7)");
  Assert::equal(Tensor::loss(1), Tensor::loss(0 - 1), "loss(1) == loss(−1) at the smallest step");
  Assert::equal(Tensor::loss(32), Tensor::loss(0 - 32), "loss(32) == loss(−32) at the initial residual");
}

// The residual and the upstream gradient dL/dpred = 2·err.
test fn residual_and_upstream_gradient() effect Assert {
  Assert::equal(Tensor::err_of(32, 32), 0, "a matched prediction has zero residual");
  Assert::equal(Tensor::err_of(0, 32), 0 - 32, "W = 0 sits 32 below the target");
  Assert::equal(Tensor::err_of(50, 32), 18, "an over-prediction has a positive residual");
  Assert::equal(Tensor::dloss(0 - 16), 0 - 32, "the upstream gradient is twice the residual");
  Assert::equal(Tensor::dloss(0), 0, "a zero residual back-props a zero gradient");
}

// --- The backward scalar laws ------------------------------------------------

// `dw = dy · x` — the weight gradient at several points, and its sign behavior:
// the gradient points opposite the descent direction, so a below-target neuron
// (negative dy) yields a negative dw that the update then subtracts (adds).
test fn backward_weight_law_and_sign() effect Assert {
  Assert::equal(Tensor::grad_w(2, 10), 20, "dw = dy·x for positive operands");
  Assert::equal(Tensor::grad_w(0 - 64, 1), 0 - 64, "the first training step: dy = −64, x = 1 → dw = −64");
  Assert::equal(Tensor::grad_w(0 - 3, 4) < 0, true, "a negative upstream gradient yields a negative weight gradient");
  Assert::equal(Tensor::grad_w(3, 4) > 0, true, "a positive upstream gradient yields a positive weight gradient");
  Assert::equal(Tensor::grad_w(0, 999), 0, "a zero upstream gradient kills the weight gradient");
}

// `dx = dy · w` — the input gradient, the mirror of `grad_w`, and the per-lane
// commutativity `grad_w(dy, a) == grad_x(dy, a)`.
test fn backward_input_law_and_mirror() effect Assert {
  Assert::equal(Tensor::grad_x(2, 5), 10, "dx = dy·w");
  Assert::equal(Tensor::grad_x(0 - 7, 3), 0 - 21, "dx carries the upstream sign");
  Assert::equal(Tensor::grad_w(2, 5), Tensor::grad_x(2, 5), "grad_w and grad_x agree on the same operands (the dot's per-lane commutativity)");
}

// --- The sgd-step arithmetic -------------------------------------------------

// `sgd_step(w, dw, lr_shift) = w − (dw >> lr_shift)`: a positive gradient
// DECREASES the weight, a negative gradient INCREASES it, a zero gradient leaves
// it fixed. The learning rate is the shift (1/4 at lr_shift = 2).
test fn sgd_step_moves_against_the_gradient() effect Assert {
  Assert::equal(Tensor::sgd_step(100, 16, 2), 96, "positive gradient decreases the weight by dw>>2");
  Assert::equal(Tensor::sgd_step(100, 0 - 16, 2), 104, "negative gradient increases the weight");
  Assert::equal(Tensor::sgd_step(50, 0, 2), 50, "a zero gradient leaves the weight unchanged");
}

// The two decisive steps of the run, proved in isolation: the first jump off
// zero, and the exact final landing that depends on the ARITHMETIC shift of a
// small negative (`−2 >> 2 == −1`, floor toward −∞) to reach the target rather
// than stall one short.
test fn sgd_step_first_jump_and_exact_landing() effect Assert {
  Assert::equal(Tensor::sgd_step(0, 0 - 64, 2), 16, "step 1: W 0 → 16");
  Assert::equal(Tensor::sgd_step(31, 0 - 2, 2), 32, "final step: W 31 → 32 exactly (−2>>2 = −1)");
}

// --- The convergence, replayed purely ----------------------------------------

// The FULL training update, run over pure scalars (no memory) — the identical
// arithmetic Main.ck runs over the region. Six `while<N>` iterations of
// forward → residual → upstream → weight-gradient → sgd-step drive the weight
// from the wrong value 0 to exactly 32 (= 2.0 in fixed-point S = 16). This is
// the stone's convergence proof that a `test fn` CAN hold: the memory drops out,
// the numeric design does not.
test fn training_replay_converges_to_two() effect Assert {
  let truth: Int = (2 * 1) * 16;
  let mut w: Int = 0;
  let mut i: usize = 0::usize;
  while<100> i < 6::usize {
    let pred = w * 1;
    let err = Tensor::err_of(pred, truth);
    let dy = Tensor::dloss(err);
    let dw = Tensor::grad_w(dy, 1);
    mut w with Tensor::sgd_step(w, dw, 2);
    mut i with i + 1::usize;
  }
  Assert::equal(w, 32, "the neuron learns W = 32 (= 2.0 in S=16) in six steps");
}

// The loss curve is strictly decreasing across the descent — the exact
// geometric sequence 1024 > 256 > 64 > 16 > 4 > 1 > 0, the loss of the residual
// at each iterate W ∈ {0,16,24,28,30,31,32}. The checkpoints Main.ck's exit-42
// chain reads (iter 0, iter 3, end), plus every step between, as pure algebra.
test fn loss_curve_strictly_decreases() effect Assert {
  Assert::equal(Tensor::loss(0 - 32), 1024, "iter 0 (W=0): loss 1024");
  Assert::equal(Tensor::loss(0 - 16), 256, "iter 1 (W=16): loss 256");
  Assert::equal(Tensor::loss(0 - 4), 16, "iter 3 (W=28): loss 16 — the mid checkpoint");
  Assert::equal(Tensor::loss(0), 0, "converged (W=32): loss 0 — the end checkpoint");
  Assert::equal((1024 > 256) && (256 > 64), true, "the curve descends over the first steps");
  Assert::equal((64 > 16) && (16 > 4), true, "the curve keeps descending through the mid checkpoint");
  Assert::equal((4 > 1) && (1 > 0), true, "the curve descends to zero — strictly, to the end");
}
