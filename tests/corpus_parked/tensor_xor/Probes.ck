// Probes — the CkLang-native `test fn` surface of the XOR stone, in two halves.
// HALF ONE: the PURE nonlinearity logic — the NON-STRICT (≥ 0) ReLU mask
// (`relu_mask_of`, boundary at x = 0 pins the pass-through convention) and the
// mask-apply (`masked_of`, identity-or-zero). HALF TWO: the MEMORY kernels — the
// ReLU forward as a stored bitmask over a real region (`relu_mask_grid` +
// `masked_grid`), the full batched MLP forward vs the step-0 hand table, one MLP
// step STRICTLY decreasing the loss (the gradient flows THROUGH the nonlinearity),
// and the LINEAR negative control stagnating at the floor L* = 2 > 0 — asserted
// through CkLang's OWN `test fn` surface, over regions a `test fn` acquires and
// fills. Every test below PASSES.
//
// THE PER-MODULE MEMORY WALL (the `Att.ckh` erratum, plan_training.md §6.5). A
// `test fn` may `os_acquire`/`Floor::store` directly and may call a CROSS-MODULE
// kernel that loads/stores per element (`Tensor::*`, `Xor::forward`,
// `Xor::mlp_bwd_update`, `Xor::linear_*`) — those LOWER and run green. What still
// walls is a `Floor::load` emitted in THIS module; so every region READ routes
// through `Xor::lane` (one module boundary away). NO new intrinsic, NO floor change,
// NO softmax/exp/`/`/float — pure CkLang.

mod Probes

// ── HALF ONE: the pure nonlinearity logic (no memory) ────────────────────────

// The NON-STRICT (≥ 0) ReLU mask, `bnot(sshr(x, 63))`: −1 (all ones, pass-through)
// when x ≥ 0, 0 (blocked) when x < 0. THE BOUNDARY: x = 0 MUST yield the
// pass-through mask −1 (x = 0 is on the ACTIVE side) — deliberately distinct from
// `relu`'s strict `x > 0`. This is the convention a moving-mask training run must
// hold, pinned here at the three boundary regimes.
test fn relu_mask_of_is_non_strict_ge_zero() effect Assert {
  Assert::equal(Tensor::relu_mask_of(-5), 0, "x < 0 → mask 0 (blocked)");
  Assert::equal(Tensor::relu_mask_of(-1), 0, "x = -1 → mask 0 (blocked)");
  Assert::equal(Tensor::relu_mask_of(0), -1, "x = 0 → mask -1 (PASS-THROUGH: non-strict ≥ 0)");
  Assert::equal(Tensor::relu_mask_of(1), -1, "x = 1 → mask -1 (active)");
  Assert::equal(Tensor::relu_mask_of(7), -1, "x = 7 → mask -1 (active)");
}

// The mask apply `band(a, mask)` — identity when mask = −1 (all ones), zero when
// mask = 0. The multiplicative ReLU as pure bits; the SAME law forward (H = preH &
// mask) and backward (dpreH = dH & mask).
test fn masked_of_is_identity_or_zero() effect Assert {
  Assert::equal(Tensor::masked_of(42, -1), 42, "band(42, -1) = 42 (pass-through)");
  Assert::equal(Tensor::masked_of(42, 0), 0, "band(42, 0) = 0 (blocked)");
  Assert::equal(Tensor::masked_of(-7, -1), -7, "band(-7, -1) = -7 (negative passes when mask active)");
  Assert::equal(Tensor::masked_of(-7, 0), 0, "band(-7, 0) = 0 (blocked)");
}

// The composed elementwise ReLU: relu_mask_of then masked_of is exactly max(x, 0)
// for x ≥ 0, and 0 for x < 0 — with the x = 0 lane passing through as 0.
test fn composed_relu_is_max_x_zero() effect Assert {
  Assert::equal(Tensor::masked_of(5, Tensor::relu_mask_of(5)), 5, "relu(5) = 5");
  Assert::equal(Tensor::masked_of(-3, Tensor::relu_mask_of(-3)), 0, "relu(-3) = 0");
  Assert::equal(Tensor::masked_of(0, Tensor::relu_mask_of(0)), 0, "relu(0) = 0 (pass-through, still 0)");
}

// ── HALF TWO: the MEMORY kernels, natively tested ────────────────────────────

// The ReLU forward as a STORED bitmask over a real 2×2 region: preH = [[3,-2],[0,-5]]
// → mask = [[-1,0],[-1,0]] (3≥0, -2<0, 0≥0 non-strict, -5<0) → H = preH & mask =
// [[3,0],[0,0]]. The mask is written to its OWN region; masked_grid reads it back.
test fn relu_grid_stores_mask_and_masked_grid_applies_it() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let pre  = Alloc::slice(region, 0::usize, 32::usize);   // 2×2 (rs=16, cs=8)
  let mask = Alloc::slice(region, 32::usize, 32::usize);  // 2×2
  let out  = Alloc::slice(region, 64::usize, 32::usize);  // 2×2
  Xor::put(pre, 0::usize, 3); Xor::put(pre, 1::usize, -2);
  Xor::put(pre, 2::usize, 0); Xor::put(pre, 3::usize, -5);
  Tensor::relu_mask_grid(pre, mask, 2::usize, 2::usize, 16::usize, 8::usize, 16::usize, 8::usize);
  Tensor::masked_grid(pre, mask, out, 2::usize, 2::usize, 16::usize, 8::usize, 16::usize, 8::usize, 16::usize, 8::usize);
  // stored mask (bitwise): -1 where pre ≥ 0 (incl. the 0 lane), else 0.
  Assert::equal(Xor::lane(mask, 0::usize), -1, "mask(3)  = -1 (active)");
  Assert::equal(Xor::lane(mask, 1::usize), 0,  "mask(-2) = 0 (blocked)");
  Assert::equal(Xor::lane(mask, 2::usize), -1, "mask(0)  = -1 (non-strict: 0 passes)");
  Assert::equal(Xor::lane(mask, 3::usize), 0,  "mask(-5) = 0 (blocked)");
  // H = preH & mask.
  Assert::equal(Xor::lane(out, 0::usize), 3, "H(3)  = 3");
  Assert::equal(Xor::lane(out, 1::usize), 0, "H(-2) = 0");
  Assert::equal(Xor::lane(out, 2::usize), 0, "H(0)  = 0");
  Assert::equal(Xor::lane(out, 3::usize), 0, "H(-5) = 0");
  Alloc::os_release(region);
}

// The full batched MLP forward at the INITIAL weights, vs the step-0 hand table:
// preH = [[0,1],[1,-2],[-2,2],[-1,-1]], mask = [[-1,-1],[-1,0],[0,-1],[0,0]],
// H = [[0,1],[1,0],[0,2],[0,0]], pred = (-1,-1,-2,0). One `test fn` acquires the
// region, fills X/W1/w2, calls `Xor::forward`, reads back through `Xor::lane`.
test fn forward_reproduces_step0_hand_mlp() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let x    = Alloc::slice(region, 0::usize, 96::usize);
  let w1   = Alloc::slice(region, 96::usize, 48::usize);
  let w2   = Alloc::slice(region, 144::usize, 16::usize);
  let preh = Alloc::slice(region, 160::usize, 64::usize);
  let mask = Alloc::slice(region, 224::usize, 64::usize);
  let h    = Alloc::slice(region, 288::usize, 64::usize);
  let pred = Alloc::slice(region, 352::usize, 32::usize);
  Xor::put(x, 0::usize, 0); Xor::put(x, 1::usize, 0); Xor::put(x, 2::usize, 1);
  Xor::put(x, 3::usize, 0); Xor::put(x, 4::usize, 1); Xor::put(x, 5::usize, 1);
  Xor::put(x, 6::usize, 1); Xor::put(x, 7::usize, 0); Xor::put(x, 8::usize, 1);
  Xor::put(x, 9::usize, 1); Xor::put(x, 10::usize, 1); Xor::put(x, 11::usize, 1);
  Xor::put(w1, 0::usize, -2); Xor::put(w1, 1::usize, 1);
  Xor::put(w1, 2::usize, 1);  Xor::put(w1, 3::usize, -3);
  Xor::put(w1, 4::usize, 0);  Xor::put(w1, 5::usize, 1);
  Xor::put(w2, 0::usize, -1); Xor::put(w2, 1::usize, -1);
  Xor::forward(x, w1, w2, preh, mask, h, pred);
  // preH = X·W1.
  Assert::equal(Xor::lane(preh, 0::usize), 0,  "preH[0,0] = 0");
  Assert::equal(Xor::lane(preh, 1::usize), 1,  "preH[0,1] = 1");
  Assert::equal(Xor::lane(preh, 3::usize), -2, "preH[1,1] = -2");
  Assert::equal(Xor::lane(preh, 4::usize), -2, "preH[2,0] = -2");
  Assert::equal(Xor::lane(preh, 5::usize), 2,  "preH[2,1] = 2");
  // mask = relu_mask(preH), bitwise -1/0 (non-strict ≥ 0).
  Assert::equal(Xor::lane(mask, 0::usize), -1, "mask[0,0] = -1 (0 ≥ 0 passes)");
  Assert::equal(Xor::lane(mask, 3::usize), 0,  "mask[1,1] = 0 (-2 < 0)");
  Assert::equal(Xor::lane(mask, 4::usize), 0,  "mask[2,0] = 0 (-2 < 0)");
  Assert::equal(Xor::lane(mask, 5::usize), -1, "mask[2,1] = -1 (2 ≥ 0)");
  // H = preH & mask.
  Assert::equal(Xor::lane(h, 5::usize), 2, "H[2,1] = 2 (2 passes)");
  Assert::equal(Xor::lane(h, 4::usize), 0, "H[2,0] = 0 (-2 blocked)");
  // pred = H·w2 = (-1,-1,-2,0).
  Assert::equal(Xor::lane(pred, 0::usize), -1, "pred[0] = -1");
  Assert::equal(Xor::lane(pred, 2::usize), -2, "pred[2] = -2");
  Assert::equal(Xor::lane(pred, 3::usize), 0,  "pred[3] = 0");
  Alloc::os_release(region);
}

// One MLP step STRICTLY decreases the loss — the gradient flows THROUGH the ReLU:
// L0 = 14 (init), after one `mlp_bwd_update` (lr = shift 3) the re-forward gives
// L1 = 1 < 14. The hidden layer LEARNS (a linear layer cannot — see below).
test fn mlp_step_decreases_loss_through_the_nonlinearity() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let x     = Alloc::slice(region, 0::usize, 96::usize);
  let t     = Alloc::slice(region, 96::usize, 32::usize);
  let w1    = Alloc::slice(region, 128::usize, 48::usize);
  let w2    = Alloc::slice(region, 176::usize, 16::usize);
  let preh  = Alloc::slice(region, 192::usize, 64::usize);
  let mask  = Alloc::slice(region, 256::usize, 64::usize);
  let h     = Alloc::slice(region, 320::usize, 64::usize);
  let pred  = Alloc::slice(region, 384::usize, 32::usize);
  let dout  = Alloc::slice(region, 416::usize, 32::usize);
  let dw2   = Alloc::slice(region, 448::usize, 16::usize);
  let dh    = Alloc::slice(region, 464::usize, 64::usize);
  let dpreh = Alloc::slice(region, 528::usize, 64::usize);
  let dw1   = Alloc::slice(region, 592::usize, 48::usize);
  Xor::put(x, 0::usize, 0); Xor::put(x, 1::usize, 0); Xor::put(x, 2::usize, 1);
  Xor::put(x, 3::usize, 0); Xor::put(x, 4::usize, 1); Xor::put(x, 5::usize, 1);
  Xor::put(x, 6::usize, 1); Xor::put(x, 7::usize, 0); Xor::put(x, 8::usize, 1);
  Xor::put(x, 9::usize, 1); Xor::put(x, 10::usize, 1); Xor::put(x, 11::usize, 1);
  Xor::put(t, 0::usize, 0); Xor::put(t, 1::usize, 1); Xor::put(t, 2::usize, 1); Xor::put(t, 3::usize, 0);
  Xor::put(w1, 0::usize, -2); Xor::put(w1, 1::usize, 1);
  Xor::put(w1, 2::usize, 1);  Xor::put(w1, 3::usize, -3);
  Xor::put(w1, 4::usize, 0);  Xor::put(w1, 5::usize, 1);
  Xor::put(w2, 0::usize, -1); Xor::put(w2, 1::usize, -1);
  Xor::forward(x, w1, w2, preh, mask, h, pred);
  let loss0 = Tensor::sse(pred, t, 4::usize);
  Assert::equal(loss0, 14, "initial MLP loss L0 = 14");
  Xor::mlp_bwd_update(x, w1, w2, t, mask, h, pred, dout, dw2, dh, dpreh, dw1);
  Xor::forward(x, w1, w2, preh, mask, h, pred);
  let loss1 = Tensor::sse(pred, t, 4::usize);
  Assert::equal(loss1, 1, "post-step MLP loss L1 = 1");
  Assert::equal(loss0 > loss1, true, "the hidden layer LEARNED: L0 > L1 (gradient through the ReLU)");
  // W1's bias-row h2 cell moved 1 → 0 (the one lane whose shifted gradient is nonzero).
  Assert::equal(Xor::lane(w1, 5::usize), 0, "W1 bias-h2 cell moved 1 → 0 (moved THROUGH the nonlinearity)");
  Alloc::os_release(region);
}

// The LINEAR negative control CANNOT learn XOR: pred = X·w (no hidden layer, no
// ReLU), w_init = (-1,-1,0), lr = shift 3. Loss 12 → 10 → 2, then stagnates: one
// more step leaves w = (0,0,1) bit-unchanged. L* = 2 > 0 is the floor a line cannot
// beat — the contrast that makes the hidden layer necessary.
test fn linear_control_stagnates_at_the_floor() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let x     = Alloc::slice(region, 0::usize, 96::usize);
  let t     = Alloc::slice(region, 96::usize, 32::usize);
  let lw    = Alloc::slice(region, 128::usize, 24::usize);
  let lpred = Alloc::slice(region, 152::usize, 32::usize);
  let ldout = Alloc::slice(region, 184::usize, 32::usize);
  let ldw   = Alloc::slice(region, 216::usize, 24::usize);
  Xor::put(x, 0::usize, 0); Xor::put(x, 1::usize, 0); Xor::put(x, 2::usize, 1);
  Xor::put(x, 3::usize, 0); Xor::put(x, 4::usize, 1); Xor::put(x, 5::usize, 1);
  Xor::put(x, 6::usize, 1); Xor::put(x, 7::usize, 0); Xor::put(x, 8::usize, 1);
  Xor::put(x, 9::usize, 1); Xor::put(x, 10::usize, 1); Xor::put(x, 11::usize, 1);
  Xor::put(t, 0::usize, 0); Xor::put(t, 1::usize, 1); Xor::put(t, 2::usize, 1); Xor::put(t, 3::usize, 0);
  Xor::put(lw, 0::usize, -1); Xor::put(lw, 1::usize, -1); Xor::put(lw, 2::usize, 0);
  Xor::linear_forward(x, lw, lpred);
  Assert::equal(Tensor::sse(lpred, t, 4::usize), 12, "linear loss step 0 = 12");
  Xor::linear_step(x, lw, t, lpred, ldout, ldw);
  Xor::linear_forward(x, lw, lpred);
  Assert::equal(Tensor::sse(lpred, t, 4::usize), 10, "linear loss step 1 = 10");
  Xor::linear_step(x, lw, t, lpred, ldout, ldw);
  Xor::linear_forward(x, lw, lpred);
  Assert::equal(Tensor::sse(lpred, t, 4::usize), 2, "linear loss step 2 = 2 (the floor L* > 0)");
  // fixed point: one more step leaves w bit-unchanged at (0,0,1).
  Xor::linear_step(x, lw, t, lpred, ldout, ldw);
  Assert::equal(Xor::lane(lw, 0::usize), 0, "linear w0 = 0 (fixed)");
  Assert::equal(Xor::lane(lw, 1::usize), 0, "linear w1 = 0 (fixed)");
  Assert::equal(Xor::lane(lw, 2::usize), 1, "linear w2 = 1 (fixed) — a line's best against XOR");
  Alloc::os_release(region);
}
