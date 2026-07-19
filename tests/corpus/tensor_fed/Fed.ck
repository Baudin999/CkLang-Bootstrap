// Fed — impl: the federation stone's PURE cores. Public surface + prose in
// Fed.ckh. Every body is pure scalar arithmetic over the floor (and Tensor's
// pure gradient cores) — no memory, no effect — so a `test fn` (Probes.ck) can
// hold every one, and Main.ck runs the same arithmetic it wraps over regions.
// One law, two call sites.

mod Fed

// The federation shape in closed form.
fn k_shards() -> Int = 2

// The K = 2 FedAvg merge: the average of two weights as one arithmetic right
// shift (floor toward −∞), no `/` (debt #51). Even sum → exact average.
fn merge2(a: Int, b: Int) -> Int = (a + b) >> 1

// One shard local SGD step, the pure scalar mirror of the Region four-kernel
// recipe. `pred = w·x`; the upstream gradient `dy = 2·err` and the weight
// gradient `dw = dy·x` ride Tensor's pure cores; `sgd_step` applies the shift.
fn shard_step(w: Int, x: Int, truth: Int, lr_shift: Int) -> Int {
  let pred = w * x;
  let dw = Tensor::grad_w(Tensor::dloss(Tensor::err_of(pred, truth)), x);
  Tensor::sgd_step(w, dw, lr_shift)
}

// One centralized union step: the SUMMED-gradient SGD step over BOTH samples at
// a shared weight. `dwA`/`dwB` are each a shard's weight gradient at `w`; the
// update descends their sum. The shift is the shards' shift + 1 (the extra
// halving the K = 2 average applies), so from a shared start this single step
// EQUALS the FedAvg merge of two one-step shards.
fn union_step(w: Int, xA: Int, tA: Int, xB: Int, tB: Int, lr_shift: Int) -> Int {
  let predA = w * xA;
  let predB = w * xB;
  let dwA = Tensor::grad_w(Tensor::dloss(Tensor::err_of(predA, tA)), xA);
  let dwB = Tensor::grad_w(Tensor::dloss(Tensor::err_of(predB, tB)), xB);
  Tensor::sgd_step(w, dwA + dwB, lr_shift)
}

// The two-sample total squared-error loss at a shared weight — zero IFF `w`
// predicts both samples exactly. The post-merge convergence witness.
fn total_loss(w: Int, xA: Int, tA: Int, xB: Int, tB: Int) -> Int {
  let lA = Tensor::loss(Tensor::err_of(w * xA, tA));
  let lB = Tensor::loss(Tensor::err_of(w * xB, tB));
  lA + lB
}

// One requirement: 0 when it holds, else the check's failure code.
fn req(ok: Bool, code: Int) -> Int {
  match ok {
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

// The difference requirement: 0 when the two values DIFFER, else the code (the
// dual of `req`'s equality — fails when they are equal).
fn differ(a: Int, b: Int, code: Int) -> Int {
  match a == b {
    true  -> code
    false -> 0
  }
}
