// Xor — impl: the shared region accessors, the verdict atoms, and the two
// composed training recipes (the MLP with a hidden ReLU layer, and the LINEAR
// negative control) that BOTH Main.ck (the exit-42 proof chain) and Probes.ck (the
// native test fns) call. `put`/`lane` are the cross-module doorway that makes the
// memory kernels test-reachable (the per-module memory wall, `Att.ckh` erratum);
// the verdict atoms are pure scalar folds. Every recipe is REUSE of `Tensor.ck`'s
// existing matmul/backward/sgd kernels + the new ReLU-mask kernels — NO new
// intrinsic, NO floor change, NO `/`, NO float. One law, two call sites.

mod Xor

fn put(r: Region, i: usize, v: Int) -> Unit = Floor::store::<Int>(Floor::address_at(r, i * 8::usize), v)

fn lane(r: Region, i: usize) -> Int = Floor::load::<Int>(Floor::address_at(r, i * 8::usize))

fn bad(got: Int, want: Int, code: Int) -> Int {
  match got == want {
    true  -> 0
    false -> code
  }
}

fn bad_ne(got: Int, forbidden: Int, code: Int) -> Int {
  match got == forbidden {
    true  -> code
    false -> 0
  }
}

fn first(sofar: Int, next: Int) -> Int {
  match sofar == 0 {
    true  -> next
    false -> sofar
  }
}

// ── The MLP forward (X → preH → ReLU mask → H → pred) ─────────────────────────
// Batched over all 4 XOR samples as one matmul's M dimension. Geometry is the
// stone's own 4×3·3×2 shape (X 4×3, W1 3×2, hidden H 4×2, w2 2×1, pred 4×1), dense
// row-major (`rs = cols*8`, `cs = 8`). The mask is STORED to `mask` here at forward
// time and reused by the backward — never recomputed. `preH = X·W1`,
// `mask = relu_mask(preH)` (non-strict ≥ 0), `H = preH & mask` (ReLU), `pred = H·w2`.
fn forward(x: Region, w1: Region, w2: Region, preH: Region, mask: Region, h: Region, pred: Region) -> Unit {
  Tensor::matmul(x, w1, preH, 4::usize, 3::usize, 2::usize, 24::usize, 8::usize, 16::usize, 8::usize, 16::usize, 8::usize);
  Tensor::relu_mask_grid(preH, mask, 4::usize, 2::usize, 16::usize, 8::usize, 16::usize, 8::usize);
  Tensor::masked_grid(preH, mask, h, 4::usize, 2::usize, 16::usize, 8::usize, 16::usize, 8::usize, 16::usize, 8::usize);
  Tensor::matmul(h, w2, pred, 4::usize, 2::usize, 1::usize, 16::usize, 8::usize, 8::usize, 8::usize, 8::usize, 8::usize)
}

// One MLP backward + SGD update, given a forward already computed (pred + the stored
// `mask`). The gradient flows THROUGH the nonlinearity: `dout = 2(pred−T)`
// (backward_loss), `dw2 = Hᵀ·dout` (backward_b), `dH = dout·w2ᵀ` (backward_a),
// `dpreH = dH & mask` (masked_grid — the SAME mask the forward stored), `dW1 =
// Xᵀ·dpreH` (backward_b); then `W1 −= dW1 >> 3`, `w2 −= dw2 >> 3` (sgd_update, the
// learning rate a RIGHT SHIFT, no divide). Pure REUSE of the matmul/backward kernels
// + the mask apply.
fn mlp_bwd_update(x: Region, w1: Region, w2: Region, t: Region, mask: Region, h: Region, pred: Region, dout: Region, dw2: Region, dH: Region, dpreH: Region, dW1: Region) -> Unit {
  Tensor::backward_loss(pred, t, dout, 4::usize);
  Tensor::backward_b(h, dout, dw2, 4::usize, 2::usize, 1::usize, 16::usize, 8::usize, 8::usize, 8::usize, 8::usize, 8::usize);
  Tensor::backward_a(dout, w2, dH, 4::usize, 2::usize, 1::usize, 8::usize, 8::usize, 8::usize, 8::usize, 16::usize, 8::usize);
  Tensor::masked_grid(dH, mask, dpreH, 4::usize, 2::usize, 16::usize, 8::usize, 16::usize, 8::usize, 16::usize, 8::usize);
  Tensor::backward_b(x, dpreH, dW1, 4::usize, 3::usize, 2::usize, 24::usize, 8::usize, 16::usize, 8::usize, 16::usize, 8::usize);
  Tensor::sgd_update(w1, dW1, 6::usize, 3);
  Tensor::sgd_update(w2, dw2, 2::usize, 3)
}

// ── The LINEAR negative control (no hidden layer, no ReLU) ────────────────────
// `pred = X·w` (w a length-3 vector); the same augmented X, the same integer/shift
// discipline. A line CANNOT learn XOR — this control stagnates at the proven floor
// L* = 2 > 0 while the MLP above reaches 0, the stone's headline contrast.
fn linear_forward(x: Region, w: Region, pred: Region) -> Unit =
  Tensor::matmul(x, w, pred, 4::usize, 3::usize, 1::usize, 24::usize, 8::usize, 8::usize, 8::usize, 8::usize, 8::usize)

// One linear step: forward `pred = X·w`, `dout = 2(pred−T)` (backward_loss),
// `dw = Xᵀ·dout` (backward_b), `w −= dw >> 3` (sgd_update). No hidden layer, no mask.
fn linear_step(x: Region, w: Region, t: Region, pred: Region, dout: Region, dw: Region) -> Unit {
  Tensor::matmul(x, w, pred, 4::usize, 3::usize, 1::usize, 24::usize, 8::usize, 8::usize, 8::usize, 8::usize, 8::usize);
  Tensor::backward_loss(pred, t, dout, 4::usize);
  Tensor::backward_b(x, dout, dw, 4::usize, 3::usize, 1::usize, 24::usize, 8::usize, 8::usize, 8::usize, 8::usize, 8::usize);
  Tensor::sgd_update(w, dw, 3::usize, 3)
}
