// tensor_xor — the "XOR stair" stone: the FIRST hidden-layer, FIRST-nonlinearity
// training proof. A 2-layer MLP with a ReLU hidden layer learns XOR — the canonical
// not-linearly-separable function a single layer provably CANNOT fit — entirely in
// integer arithmetic over the matmul substrate. The gradient flows THROUGH the
// nonlinearity (a stored ReLU bitmask), the loss reaches EXACTLY 0, and a LINEAR
// control run stagnates at the proven floor L* = 2 > 0. NO softmax, NO exp, NO
// normalization, NO `/`, NO float — every op is add/sub/mul/shift/compare/bitand/
// load/store (the owner's integer-native mandate, plan_training.md §5/§7). All
// CkLang over `Tensor.ck` (matmul / backward_a / backward_b / backward_loss /
// sse / sgd_update — REUSE) + the ONE new capability: the elementwise ReLU as a
// STORED bitmask (`relu_mask_grid` / `masked_grid`, over the `sshr`/`bnot`/`band`
// leaves). One up-front region, fixed-point `Int` lanes, no allocation in the loop.
//
// ─── THE ARCHITECTURE, BY HAND ────────────────────────────────────────────────
// 4 XOR samples, augmented with a constant bias column. X is 4×3 (rows = samples,
// cols = [x1, x2, 1]); T = (0,1,1,0). W1 is 3×2 (the hidden layer), w2 length-2
// (output, no bias). S = 1 — pure integers, no fixed-point rescale (matmul is a bare
// `:=` accumulate). lr = 1/8 = RIGHT SHIFT 3, shared by both layers.
//
//   X = | 0 0 1 |   T = (0,1,1,0)   W1_init = | -2  1 |   w2_init = (-1,-1)
//       | 0 1 1 |                             |  1 -3 |
//       | 1 0 1 |                             |  0  1 |
//       | 1 1 1 |
//
// FORWARD (batched — all 4 samples as one matmul's M dimension):
//   preH (4×2) = X · W1                          -- Tensor::matmul
//   mask (4×2) = relu_mask(preH)  = ~(preH>>63)  -- NEW: the NON-STRICT ≥0 mask,
//                                                   STORED (reused by backward)
//   H    (4×2) = preH & mask                     -- NEW: ReLU as a bit-AND
//   pred (4)   = H · w2                          -- Tensor::matmul (N=1)
// BACKWARD (the gradient THROUGH the ReLU):
//   dout  (4)   = 2·(pred − T)                   -- Tensor::backward_loss
//   dw2   (2)   = Hᵀ · dout                      -- Tensor::backward_b
//   dH    (4×2) = dout · w2ᵀ                     -- Tensor::backward_a
//   dpreH (4×2) = dH & mask                      -- NEW: SAME stored mask
//   dW1   (3×2) = Xᵀ · dpreH                     -- Tensor::backward_b
// UPDATE: W1 -= dW1 >> 3 ; w2 -= dw2 >> 3        -- Tensor::sgd_update
//
// ─── THE TRAJECTORY (MLP, exact — hand-verified) ──────────────────────────────
//   step | loss | W1                    | w2     | pred
//    0   |  14  | [[-2,1],[1,-3],[0,1]] | (-1,-1)| (-1,-1,-2,0)
//    1   |   1  | [[-2,1],[1,-3],[0,0]] | ( 0, 1)| ( 0, 0, 1,0)
//    2   |   0  | [[-2,1],[1,-3],[0,0]] | ( 1, 1)| ( 0, 1, 1,0)   ← == T, converged
// Loss 14 → 1 → 0 (strictly decreasing, hits 0 at step 2). W1's bias-row h2 cell
// moves 1 → 0 — gradient THROUGH the nonlinearity; every other cell's shifted
// gradient floors to 0. The ReLU mask is bit-CONSTANT across all three forwards
// (training is linear-within-mask). After step 2, one more step is a NO-OP (pred=T,
// gradients 0) — a genuine fixed point.
//
//   mask (constant, per sample × hidden unit; 1 = active/pass, 0 = blocked):
//     1 1   (0,0)     -- preH row 0 both ≥ 0 (incl. the =0 lanes: non-strict!)
//     1 0   (0,1)
//     0 1   (1,0)
//     0 0   (1,1)
//
// ─── THE LINEAR NEGATIVE CONTROL (XOR-2) ──────────────────────────────────────
// pred = X·w (length-3 w, NO hidden layer, NO ReLU). w_init=(-1,-1,0), shift 3:
//   step | loss | w         | pred
//    0   |  12  | (-1,-1,0) | (0,-1,-1,-2)
//    1   |  10  | ( 0, 0,2) | (2, 2, 2, 2)
//    2   |   2  | ( 0, 0,1) | (1, 1, 1, 1)   ← stagnation, dw=(2,2,4)>>3 = 0
//    3   |   2  | ( 0, 0,1) unchanged (a genuine fixed point)
// Loss 12 → 10 → 2, then flat forever. The floor L* = 2 > 0 (brute-forced over
// [-4,4]³) is the headline: a line CANNOT learn XOR, the hidden layer CAN.
//
// ─── THE EXIT-42 PROOF CHAIN (plan_training.md §8, tensor_xor table) ───────────
// First-failure-wins fold; each check names its own code (10..22), else 42.
//   XOR-1 forward exactness: preds == (0,1,1,0) [10], W1_final [11], w2_final [12].
//   XOR-2 linear control: loss 12 [13], 10 [14], 2 [15]=L*, fixed point w=(0,0,1) [16].
//   XOR-3 convergence + mask law: loss 14 [17], 1 [18], 0 [19], mask constant [20],
//         W1 moved (bias cell 1→0) [21], MLP fixed point [22].
//
// ─── THE RESULTS FILE (xor.results, 29 deterministic words = 232 bytes) ────────
//   [0..5]   W1_final (row-major)           (-2,1,1,-3,0,0)
//   [6..7]   w2_final                        (1,1)
//   [8..10]  MLP loss curve                  (14,1,0)
//   [11..14] final predictions               (0,1,1,0)
//   [15..22] ReLU mask (normalized 1/0)      (1,1,1,0,0,1,0,0)
//   [23..25] linear-control loss curve       (12,10,2)
//   [26..28] linear-control final w          (0,0,1)

mod Main

fn main() -> Int {
  let region = Alloc::os_acquire(65536::usize);
  // ── The MLP tensors (dense row-major Int lanes). ──
  let x     = Alloc::slice(region, 0::usize, 96::usize);     // X    4×3 (rs=24, cs=8)
  let t     = Alloc::slice(region, 96::usize, 32::usize);    // T    4
  let w1    = Alloc::slice(region, 128::usize, 48::usize);   // W1   3×2 (rs=16, cs=8)
  let w2    = Alloc::slice(region, 176::usize, 16::usize);   // w2   2
  let preh  = Alloc::slice(region, 192::usize, 64::usize);   // preH 4×2
  let m0    = Alloc::slice(region, 256::usize, 64::usize);   // mask @ forward 0
  let m1    = Alloc::slice(region, 320::usize, 64::usize);   // mask @ forward 1
  let m2    = Alloc::slice(region, 384::usize, 64::usize);   // mask @ forward 2
  let h     = Alloc::slice(region, 448::usize, 64::usize);   // H    4×2
  let pred  = Alloc::slice(region, 512::usize, 32::usize);   // pred 4
  let dout  = Alloc::slice(region, 544::usize, 32::usize);   // dout 4
  let dw2   = Alloc::slice(region, 576::usize, 16::usize);   // dw2  2
  let dh    = Alloc::slice(region, 592::usize, 64::usize);   // dH   4×2
  let dpreh = Alloc::slice(region, 656::usize, 64::usize);   // dpreH 4×2
  let dw1   = Alloc::slice(region, 720::usize, 48::usize);   // dW1  3×2
  // ── The linear negative-control tensors (reuse x, t). ──
  let lw    = Alloc::slice(region, 768::usize, 24::usize);   // w    3
  let lpred = Alloc::slice(region, 792::usize, 32::usize);   // pred 4
  let ldout = Alloc::slice(region, 824::usize, 32::usize);   // dout 4
  let ldw   = Alloc::slice(region, 856::usize, 24::usize);   // dw   3
  // ── The results slice. ──
  let results = Alloc::slice(region, 880::usize, 232::usize);

  // X = [[0,0,1],[0,1,1],[1,0,1],[1,1,1]] (augmented XOR inputs).
  Xor::put(x, 0::usize, 0); Xor::put(x, 1::usize, 0); Xor::put(x, 2::usize, 1);
  Xor::put(x, 3::usize, 0); Xor::put(x, 4::usize, 1); Xor::put(x, 5::usize, 1);
  Xor::put(x, 6::usize, 1); Xor::put(x, 7::usize, 0); Xor::put(x, 8::usize, 1);
  Xor::put(x, 9::usize, 1); Xor::put(x, 10::usize, 1); Xor::put(x, 11::usize, 1);
  // T = (0,1,1,0).
  Xor::put(t, 0::usize, 0); Xor::put(t, 1::usize, 1); Xor::put(t, 2::usize, 1); Xor::put(t, 3::usize, 0);
  // W1_init = [[-2,1],[1,-3],[0,1]].
  Xor::put(w1, 0::usize, -2); Xor::put(w1, 1::usize, 1);
  Xor::put(w1, 2::usize, 1);  Xor::put(w1, 3::usize, -3);
  Xor::put(w1, 4::usize, 0);  Xor::put(w1, 5::usize, 1);
  // w2_init = (-1,-1).
  Xor::put(w2, 0::usize, -1); Xor::put(w2, 1::usize, -1);

  // ── MLP: pass 0 (forward at init) → loss 14, mask m0, then update 1. ──
  Xor::forward(x, w1, w2, preh, m0, h, pred);
  let loss0 = Tensor::sse(pred, t, 4::usize);
  Xor::mlp_bwd_update(x, w1, w2, t, m0, h, pred, dout, dw2, dh, dpreh, dw1);
  // ── MLP: pass 1 → loss 1, mask m1, then update 2. ──
  Xor::forward(x, w1, w2, preh, m1, h, pred);
  let loss1 = Tensor::sse(pred, t, 4::usize);
  Xor::mlp_bwd_update(x, w1, w2, t, m1, h, pred, dout, dw2, dh, dpreh, dw1);
  // ── MLP: pass 2 (converged) → loss 0, mask m2. This is the final state. ──
  Xor::forward(x, w1, w2, preh, m2, h, pred);
  let loss2 = Tensor::sse(pred, t, 4::usize);

  // Capture the converged predictions, weights, and the three masks (BEFORE the
  // fixed-point step — the Fed law: the verdict/results read only locals).
  let p0 = Xor::lane(pred, 0::usize); let p1 = Xor::lane(pred, 1::usize);
  let p2 = Xor::lane(pred, 2::usize); let p3 = Xor::lane(pred, 3::usize);
  let w1f0 = Xor::lane(w1, 0::usize); let w1f1 = Xor::lane(w1, 1::usize);
  let w1f2 = Xor::lane(w1, 2::usize); let w1f3 = Xor::lane(w1, 3::usize);
  let w1f4 = Xor::lane(w1, 4::usize); let w1f5 = Xor::lane(w1, 5::usize);
  let w2f0 = Xor::lane(w2, 0::usize); let w2f1 = Xor::lane(w2, 1::usize);
  let a0 = Xor::lane(m0, 0::usize); let a1 = Xor::lane(m0, 1::usize); let a2 = Xor::lane(m0, 2::usize); let a3 = Xor::lane(m0, 3::usize);
  let a4 = Xor::lane(m0, 4::usize); let a5 = Xor::lane(m0, 5::usize); let a6 = Xor::lane(m0, 6::usize); let a7 = Xor::lane(m0, 7::usize);
  let b0 = Xor::lane(m1, 0::usize); let b1 = Xor::lane(m1, 1::usize); let b2 = Xor::lane(m1, 2::usize); let b3 = Xor::lane(m1, 3::usize);
  let b4 = Xor::lane(m1, 4::usize); let b5 = Xor::lane(m1, 5::usize); let b6 = Xor::lane(m1, 6::usize); let b7 = Xor::lane(m1, 7::usize);
  let c0 = Xor::lane(m2, 0::usize); let c1 = Xor::lane(m2, 1::usize); let c2 = Xor::lane(m2, 2::usize); let c3 = Xor::lane(m2, 3::usize);
  let c4 = Xor::lane(m2, 4::usize); let c5 = Xor::lane(m2, 5::usize); let c6 = Xor::lane(m2, 6::usize); let c7 = Xor::lane(m2, 7::usize);

  // ── MLP fixed point: one MORE step (pred=T ⇒ gradients 0 ⇒ no-op), re-read. ──
  Xor::mlp_bwd_update(x, w1, w2, t, m2, h, pred, dout, dw2, dh, dpreh, dw1);
  let w1g0 = Xor::lane(w1, 0::usize); let w1g1 = Xor::lane(w1, 1::usize);
  let w1g2 = Xor::lane(w1, 2::usize); let w1g3 = Xor::lane(w1, 3::usize);
  let w1g4 = Xor::lane(w1, 4::usize); let w1g5 = Xor::lane(w1, 5::usize);
  let w2g0 = Xor::lane(w2, 0::usize); let w2g1 = Xor::lane(w2, 1::usize);

  // ── The LINEAR negative control. w_init = (-1,-1,0). ──
  Xor::put(lw, 0::usize, -1); Xor::put(lw, 1::usize, -1); Xor::put(lw, 2::usize, 0);
  Xor::linear_forward(x, lw, lpred);
  let lloss0 = Tensor::sse(lpred, t, 4::usize);            // 12
  Xor::linear_step(x, lw, t, lpred, ldout, ldw);
  Xor::linear_forward(x, lw, lpred);
  let lloss1 = Tensor::sse(lpred, t, 4::usize);            // 10
  Xor::linear_step(x, lw, t, lpred, ldout, ldw);
  Xor::linear_forward(x, lw, lpred);
  let lloss2 = Tensor::sse(lpred, t, 4::usize);            // 2 (stagnation floor)
  let lwf0 = Xor::lane(lw, 0::usize); let lwf1 = Xor::lane(lw, 1::usize); let lwf2 = Xor::lane(lw, 2::usize);
  // linear fixed point: one more step must leave w bit-unchanged.
  Xor::linear_step(x, lw, t, lpred, ldout, ldw);
  let lwg0 = Xor::lane(lw, 0::usize); let lwg1 = Xor::lane(lw, 1::usize); let lwg2 = Xor::lane(lw, 2::usize);

  // ── The check folds (each names its failure code). ──
  // XOR-1: forward exactness after training.
  let c_pred = Xor::first(Xor::bad(p0, 0, 10),
               Xor::first(Xor::bad(p1, 1, 10),
               Xor::first(Xor::bad(p2, 1, 10),
                          Xor::bad(p3, 0, 10))));
  let c_w1 = Xor::first(Xor::bad(w1f0, -2, 11),
             Xor::first(Xor::bad(w1f1, 1, 11),
             Xor::first(Xor::bad(w1f2, 1, 11),
             Xor::first(Xor::bad(w1f3, -3, 11),
             Xor::first(Xor::bad(w1f4, 0, 11),
                        Xor::bad(w1f5, 0, 11))))));
  let c_w2 = Xor::first(Xor::bad(w2f0, 1, 12), Xor::bad(w2f1, 1, 12));
  // XOR-2: the linear negative control.
  let c_lin = Xor::first(Xor::bad(lloss0, 12, 13),
              Xor::first(Xor::bad(lloss1, 10, 14),
              Xor::first(Xor::bad(lloss2, 2, 15),
              Xor::first(Xor::bad(lwf0, 0, 16),
              Xor::first(Xor::bad(lwf1, 0, 16),
              Xor::first(Xor::bad(lwf2, 1, 16),
              Xor::first(Xor::bad(lwg0, lwf0, 16),
              Xor::first(Xor::bad(lwg1, lwf1, 16),
                         Xor::bad(lwg2, lwf2, 16)))))))));
  // XOR-3: convergence + the mask law.
  let c_curve = Xor::first(Xor::bad(loss0, 14, 17),
                Xor::first(Xor::bad(loss1, 1, 18),
                           Xor::bad(loss2, 0, 19)));
  // mask constancy (20): m2 == the hand table AND m0 == m2 AND m1 == m2, bit-exact
  // (bitwise mask: -1 = active/pass, 0 = blocked).
  let c_mask_val = Xor::first(Xor::bad(c0, -1, 20),
                   Xor::first(Xor::bad(c1, -1, 20),
                   Xor::first(Xor::bad(c2, -1, 20),
                   Xor::first(Xor::bad(c3, 0, 20),
                   Xor::first(Xor::bad(c4, 0, 20),
                   Xor::first(Xor::bad(c5, -1, 20),
                   Xor::first(Xor::bad(c6, 0, 20),
                              Xor::bad(c7, 0, 20))))))));
  let c_mask_c0 = Xor::first(Xor::bad(a0, c0, 20),
                  Xor::first(Xor::bad(a1, c1, 20),
                  Xor::first(Xor::bad(a2, c2, 20),
                  Xor::first(Xor::bad(a3, c3, 20),
                  Xor::first(Xor::bad(a4, c4, 20),
                  Xor::first(Xor::bad(a5, c5, 20),
                  Xor::first(Xor::bad(a6, c6, 20),
                             Xor::bad(a7, c7, 20))))))));
  let c_mask_c1 = Xor::first(Xor::bad(b0, c0, 20),
                  Xor::first(Xor::bad(b1, c1, 20),
                  Xor::first(Xor::bad(b2, c2, 20),
                  Xor::first(Xor::bad(b3, c3, 20),
                  Xor::first(Xor::bad(b4, c4, 20),
                  Xor::first(Xor::bad(b5, c5, 20),
                  Xor::first(Xor::bad(b6, c6, 20),
                             Xor::bad(b7, c7, 20))))))));
  let c_mask = Xor::first(c_mask_val, Xor::first(c_mask_c0, c_mask_c1));
  // W1 moved (21): the bias-row h2 cell moved OFF its init value 1 (to 0).
  let c_moved = Xor::bad_ne(w1f5, 1, 21);
  // MLP fixed point (22): the extra step left every weight bit-unchanged.
  let c_fix = Xor::first(Xor::bad(w1g0, w1f0, 22),
              Xor::first(Xor::bad(w1g1, w1f1, 22),
              Xor::first(Xor::bad(w1g2, w1f2, 22),
              Xor::first(Xor::bad(w1g3, w1f3, 22),
              Xor::first(Xor::bad(w1g4, w1f4, 22),
              Xor::first(Xor::bad(w1g5, w1f5, 22),
              Xor::first(Xor::bad(w2g0, w2f0, 22),
                         Xor::bad(w2g1, w2f1, 22))))))));

  // ── Emit xor.results (29 deterministic words). ──
  Xor::put(results, 0::usize, w1f0); Xor::put(results, 1::usize, w1f1);
  Xor::put(results, 2::usize, w1f2); Xor::put(results, 3::usize, w1f3);
  Xor::put(results, 4::usize, w1f4); Xor::put(results, 5::usize, w1f5);
  Xor::put(results, 6::usize, w2f0); Xor::put(results, 7::usize, w2f1);
  Xor::put(results, 8::usize, loss0); Xor::put(results, 9::usize, loss1); Xor::put(results, 10::usize, loss2);
  Xor::put(results, 11::usize, p0); Xor::put(results, 12::usize, p1);
  Xor::put(results, 13::usize, p2); Xor::put(results, 14::usize, p3);
  // mask, normalized to {1,0} for readable display (1 = active): 1 = 0 − (−1).
  Xor::put(results, 15::usize, 0 - c0); Xor::put(results, 16::usize, 0 - c1);
  Xor::put(results, 17::usize, 0 - c2); Xor::put(results, 18::usize, 0 - c3);
  Xor::put(results, 19::usize, 0 - c4); Xor::put(results, 20::usize, 0 - c5);
  Xor::put(results, 21::usize, 0 - c6); Xor::put(results, 22::usize, 0 - c7);
  Xor::put(results, 23::usize, lloss0); Xor::put(results, 24::usize, lloss1); Xor::put(results, 25::usize, lloss2);
  Xor::put(results, 26::usize, lwf0); Xor::put(results, 27::usize, lwf1); Xor::put(results, 28::usize, lwf2);
  let fd = Floor::openat(-100, "xor.results\0"::String, 577, 420);
  Floor::write_bytes(fd, results, 232);
  Floor::close(fd);

  Alloc::os_release(region);

  // ── The verdict fold — first failing check names itself (10..22), else 42. ──
  let v0 = c_pred;                                    // XOR-1 predictions == (0,1,1,0)
  let v1 = Xor::first(v0, c_w1);                      // XOR-1 W1_final
  let v2 = Xor::first(v1, c_w2);                      // XOR-1 w2_final
  let v3 = Xor::first(v2, c_lin);                     // XOR-2 linear control (12/10/2 + fixed point)
  let v4 = Xor::first(v3, c_curve);                   // XOR-3 loss 14 → 1 → 0
  let v5 = Xor::first(v4, c_mask);                    // XOR-3 mask constant (the mask law)
  let v6 = Xor::first(v5, c_moved);                   // XOR-3 W1 actually moved
  let verdict = Xor::first(v6, c_fix);               // XOR-3 MLP fixed point
  match verdict == 0 {
    true  -> 42
    false -> verdict
  }
}
