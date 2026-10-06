// tensor_train — the "Micro-Gemma" training stone: a single linear neuron
// (`y = w · x`) that provably LEARNS `y = 2x` by gradient descent, entirely in
// CkLang over `Tensor.ck` + `Alloc`, fixed-point `Int` lanes, one up-front
// fenced region, zero float. It is the in-language miniature of the project's
// real training pipeline (../../../scripts/training/README.md — a QLoRA
// fine-tune of Gemma 4 E4B on the CkLang corpus with PyTorch/unsloth): that
// pipeline trains a model *about* CkLang; this stone closes the loop by
// expressing the training STEP itself — forward → loss → backward → update —
// natively over the floor. Same words (loss curve, checkpoints, eval), one
// substrate down.
//
// THE MODEL & THE NUMERIC DESIGN (deterministic, provably convergent).
// A length-1 weight vector `w = [W]` and input `x = [1]`; the forward is
// `pred = dot(w, x) = W`. Everything is FIXED-POINT at scale S = 16 (a real
// weight `r` is stored as `r · 16`), so the target slope `2` is the integer
// `W* = 2 · S = 32`, and the training target for the point (x = 1, y = 2) is
// `truth = 2 · x · S = 32`. Training minimises the squared error
// `loss = (pred − truth)²` by SGD.
//
// WHY IT CONVERGES, EXACTLY, BEFORE THE BOUND. The chain rule for `loss = err²`
// gives `dy = 2·err` and `dw = dy · x = 2·err` (x = 1). The update is
// `W := W − (dw >> 2)` — learning rate `1/4` on the gradient as a RIGHT SHIFT
// (debt #51: no divide). Since `dw = 2·err`, one step is `W -= err >> 1`, i.e.
// the residual HALVES every iteration: `err = −32, −16, −8, −4, −2, −1, 0`.
// The final step is exact by the ARITHMETIC shift: at `err = −1`, `dw = −2`,
// `dw >> 2 = −1` (floor toward −∞), so `W := 31 − (−1) = 32` lands precisely on
// target rather than stalling. The loss curve is the clean geometric sequence
//   iter:  0     1    2    3   4   5   6…
//   W:     0    16   24   28  30  31  32
//   loss: 1024  256  64   16   4   1   0
// strictly decreasing to 0 by iteration 6 — the honest `while<100>` bound is
// ~16× the convergence horizon, never reached. Determinism is total: integer
// lanes, no float accumulation, replayable from these constants alone.
//
// THE RUN (`fn main`, the exit-42 proof chain):
//   1. carves one 65536-byte region into the length-1 training tensors
//      (`w`, `x`, `dw`, `dx`), a 100-lane loss-curve buffer, and the length-3
//      tensors that eval the vector kernels;
//   2. runs the loop, recording the loss at each iteration into the curve;
//   3. EVAL: reads the curve at three CHECKPOINTS (iter 0, iter 3, end) and
//      asserts the loss strictly decreased and the final loss is 0 and the
//      learned weight is exactly 32 (= 2.0 in S = 16);
//   4. exercises the vector gradient kernels at length 3 with known values —
//      `backward_dot` (dw = dy·x, dx = dy·w), `sgd_update`, and `sse` — proving
//      the `while<N>` lane loops iterate correctly, not just the scalar cores.
//   Exit 42 iff every check holds; a distinct code (10..19) names the first
//   failing check (`first`/`bad`, the proof-chain fold).
//
// THE NATIVE TESTS live in Probes.ck: the PURE halves — the loss algebra, the
// backward scalar laws, the sgd-step arithmetic, and a pure replay of the whole
// convergence — asserted through CkLang's own `test fn` surface. The memory
// kernels stay under `fn main`: a `test fn` body cannot acquire or touch memory
// (the wall follows the call graph — see Probes.ck's header and tensor_matvec).

mod Main

// --- fn main: the memory kernels (the exit-42 proof chain) -----------------

// Write Int `v` into lane `lane` of `r` (lanes are 8-byte).
fn put(r: Region, lane: usize, v: Int) -> Unit = Floor::store::<Int>(Floor::address_at(r, lane * 8::usize), v)

// Read lane `lane` of `r`.
fn lane(r: Region, lane: usize) -> Int = Floor::load::<Int>(Floor::address_at(r, lane * 8::usize))

// One equality check: 0 when `got == want`, else the check's failure code.
fn bad(got: Int, want: Int, code: Int) -> Int {
  match got == want {
    true  -> 0
    false -> code
  }
}

// One strict-order check: 0 when `hi > lo` (the loss STRICTLY decreased), else
// the check's failure code. The measured, not assumed, monotonicity.
fn bad_gt(hi: Int, lo: Int, code: Int) -> Int {
  match hi > lo {
    true  -> 0
    false -> code
  }
}

// First-failure-wins fold: keep an earlier failure, else take the next result.
fn first(sofar: Int, next: Int) -> Int {
  match sofar == 0 {
    true  -> next
    false -> sofar
  }
}

// One training step, isolated in its OWN frame (the RouteParser::step pattern,
// §7): forward (`pred = dot(w, x)`), loss, backward (`dw = dy·x`, `dx = dy·w`),
// update (`w -= dw >> lr_shift`). Returns the PRE-update loss so the caller can
// plot the curve. Each region-taking call is its own statement — no two-region
// call inside one dense expression.
fn train_step(w: Region, x: Region, dw: Region, dx: Region, truth: Int, lr_shift: Int) -> Int {
  let pred = Tensor::dot(w, x, 1::usize);
  let err = Tensor::err_of(pred, truth);
  let ls = Tensor::loss(err);
  let dy = Tensor::dloss(err);
  Tensor::backward_dot(w, x, dy, dw, dx, 1::usize);
  Tensor::sgd_update(w, dw, 1::usize, lr_shift);
  ls
}

fn main() -> Int {
  let region = Alloc::os_acquire(65536::usize);
  // The length-1 training tensors.
  let w  = Alloc::slice(region, 0::usize, 8::usize);
  let x  = Alloc::slice(region, 8::usize, 8::usize);
  let dw = Alloc::slice(region, 16::usize, 8::usize);
  let dx = Alloc::slice(region, 24::usize, 8::usize);
  // The 100-lane loss curve.
  let curve = Alloc::slice(region, 32::usize, 800::usize);
  // The length-3 tensors that eval the vector kernels.
  let vw  = Alloc::slice(region, 832::usize, 24::usize);
  let vx  = Alloc::slice(region, 856::usize, 24::usize);
  let vdw = Alloc::slice(region, 880::usize, 24::usize);
  let vdx = Alloc::slice(region, 904::usize, 24::usize);
  let sw  = Alloc::slice(region, 928::usize, 24::usize);
  let sdw = Alloc::slice(region, 952::usize, 24::usize);
  let sp  = Alloc::slice(region, 976::usize, 24::usize);
  let st  = Alloc::slice(region, 1000::usize, 24::usize);

  // Initial state: weight WRONG (W = 0), input x = 1, target truth = 2·x·S = 32.
  put(w, 0::usize, 0);
  put(x, 0::usize, 1);
  let truth = (2 * 1) * 16;

  // The training loop — honest `while<100>` bound; converges by iteration 6.
  let mut i: usize = 0::usize;
  while<100> i < 100::usize {
    let ls = train_step(w, x, dw, dx, truth, 2);
    put(curve, i, ls);
    i with mut i + 1::usize;
  }

  // EVAL — read the loss curve at three checkpoints and the final state.
  let loss_start = lane(curve, 0::usize);   // iter 0, W = 0  → 1024
  let loss_mid   = lane(curve, 3::usize);   // iter 3, W = 28 → 16
  let final_pred = Tensor::dot(w, x, 1::usize);
  let final_err  = Tensor::err_of(final_pred, truth);
  let loss_end   = Tensor::loss(final_err); // converged      → 0
  let final_w    = lane(w, 0::usize);       // learned slope  → 32 (= 2.0 in S=16)

  // EVAL the vector gradient kernels at length 3 with known values.
  // backward_dot: dy = 2, x = [10,20,30], w = [3,4,5]
  //            → dw = dy·x = [20,40,60], dx = dy·w = [6,8,10].
  put(vw, 0::usize, 3); put(vw, 1::usize, 4); put(vw, 2::usize, 5);
  put(vx, 0::usize, 10); put(vx, 1::usize, 20); put(vx, 2::usize, 30);
  Tensor::backward_dot(vw, vx, 2, vdw, vdx, 3::usize);

  // sgd_update: w = [100,200,300], dw = [16,32,48], lr_shift = 2
  //          → w -= dw>>2 = [100-4, 200-8, 300-12] = [96,192,288].
  put(sw, 0::usize, 100); put(sw, 1::usize, 200); put(sw, 2::usize, 300);
  put(sdw, 0::usize, 16); put(sdw, 1::usize, 32); put(sdw, 2::usize, 48);
  Tensor::sgd_update(sw, sdw, 3::usize, 2);

  // sse: pred = [10,20,30], truth = [10,20,25] → err = [0,0,5] → 0+0+25 = 25.
  put(sp, 0::usize, 10); put(sp, 1::usize, 20); put(sp, 2::usize, 30);
  put(st, 0::usize, 10); put(st, 1::usize, 20); put(st, 2::usize, 25);
  let sse_v = Tensor::sse(sp, st, 3::usize);

  // The vector-kernel checks, each folding its three lanes to a single code.
  let c_vdw = first(bad(lane(vdw, 0::usize), 20, 16), first(bad(lane(vdw, 1::usize), 40, 16), bad(lane(vdw, 2::usize), 60, 16)));
  let c_vdx = first(bad(lane(vdx, 0::usize), 6, 17), first(bad(lane(vdx, 1::usize), 8, 17), bad(lane(vdx, 2::usize), 10, 17)));
  let c_sw  = first(bad(lane(sw, 0::usize), 96, 18), first(bad(lane(sw, 1::usize), 192, 18), bad(lane(sw, 2::usize), 288, 18)));

  // The verdict fold — first failing check names itself (10..19), else 42.
  let v0 = bad(loss_start, 1024, 10);              // forward + loss recorded the initial curve point
  let v1 = first(v0, bad(loss_mid, 16, 11));       // the iter-3 checkpoint is on the geometric curve
  let v2 = first(v1, bad_gt(loss_start, loss_mid, 12)); // loss STRICTLY decreased, start → mid
  let v3 = first(v2, bad_gt(loss_mid, loss_end, 13));   // loss STRICTLY decreased, mid → end
  let v4 = first(v3, bad(loss_end, 0, 14));        // the final loss is exactly zero — converged
  let v5 = first(v4, bad(final_w, 32, 15));        // the learned weight is 32 (= 2.0 in S=16)
  let v6 = first(v5, c_vdw);                        // backward_dot weight gradients (dw = dy·x)
  let v7 = first(v6, c_vdx);                        // backward_dot input gradients (dx = dy·w)
  let v8 = first(v7, c_sw);                         // sgd_update moved the vector weight per lane
  let v  = first(v8, bad(sse_v, 25, 19));           // sse summed the squared residuals
  match v == 0 {
    true  -> 42
    false -> v
  }
}
