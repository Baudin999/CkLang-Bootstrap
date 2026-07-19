// Fv2 — impl: the tensor_fedv2 stone's shared surface — the region accessors, the
// verdict/fold atoms, the PURE federation arithmetic (`step1`, `train_n`,
// `verdict`, `merge2`, `merge4`, `union_step`, `total_loss`), and the memory kernel
// `run_federation` that TRAINS four shards, has a coordinator REPLAY each shard's
// declared work, bit-compares submission vs replay to a per-shard verdict, and
// merges over the VERDICT-MASKED verified subset. Public surface + the full
// federation/corruption/verification prose + hand tables in Fv2.ckh. `put`/`lane`
// are the cross-module memory doorway that makes the kernel test-reachable (the
// per-module memory wall, plan_training.md §6.5); `step1` is the PURE training step
// (the tensor_train recipe collapsed to one scalar weight — it REUSES
// `Tensor::err_of`/`dloss`/`grad_w`/`sgd_step`, no new arithmetic). One law, two
// call sites (Main + Probes). NO `/`, NO exp, NO float, NO new kernel, NO floor
// change, NOTHING added to `Tensor.ck` (fedv2 is REUSE + the verification law).

mod Fv2

fn put(r: Region, i: usize, v: Int) -> Unit = Floor::store::<Int>(Floor::handle_at(r, i * 8::usize), v)

fn lane(r: Region, i: usize) -> Int = Floor::load::<Int>(Floor::handle_at(r, i * 8::usize))

// One equality check: 0 when `got == want`, else the failure `code`.
fn bad(got: Int, want: Int, code: Int) -> Int {
  match got == want {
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

// The DIFFERENCE requirement — the dual of `bad`'s equality: 0 when `a` and `b`
// DIFFER (the "honest shards genuinely differ", "the merge is pre-convergence", and
// "the naive merge diverges from the verified" claims want this), else the code.
fn differ(a: Int, b: Int, code: Int) -> Int {
  match a == b {
    true  -> code
    false -> 0
  }
}

// ── The PURE federation arithmetic (no memory) — natively test fn-provable ─────

// ONE training step, PURE: `pred = w·x`, `err = pred − truth`, `dw = 2·err·x`,
// `w := w − (dw >> lr_shift)`. The tensor_train recipe over a SINGLE scalar weight —
// a length-1 `dot` is just `w·x`, so the Region loop collapses and the step is the
// four PURE `Tensor` cores composed. REUSES `Tensor::err_of`/`dloss`/`grad_w`/
// `sgd_step`, no new arithmetic.
fn step1(w: Int, x: Int, truth: Int, lr_shift: Int) -> Int {
  let pred = w * x;
  let err = Tensor::err_of(pred, truth);
  let dy = Tensor::dloss(err);
  let dw = Tensor::grad_w(dy, x);
  Tensor::sgd_step(w, dw, lr_shift)
}

// TRAIN a scalar neuron for `steps` steps from `w0` on the sample `(x, truth)` at
// learning-rate shift `lr` — the shard's declared work, folded. This ONE function
// is BOTH a shard's training AND the coordinator's replay of its declared work: the
// replay-check law rides on the fact that replaying the identical declared
// `(x, truth, steps, lr)` from the shared init reproduces the honest shard's
// submission BIT-EXACTLY (replay is exact by DV). The while<8> bound is the shared
// bounded-everything ceiling; the declared step counts here are ≤ 2.
fn train_n(w0: Int, x: Int, truth: Int, steps: usize, lr: Int) -> Int {
  let mut w: Int = w0;
  let mut i: usize = 0::usize;
  while<8> i < steps {
    w with mut step1(w, x, truth, lr);
    i with mut i + 1::usize;
  }
  w
}

// THE REPLAY-CHECK VERDICT: 1 when a shard's submitted weight bit-equals the
// coordinator's replay of its declared work (VERIFIED — an honest shard), else 0
// (its declared work does not reproduce its submission — Byzantine, caught by
// proof). Pure scalar; `test fn`-provable directly.
fn verdict(sub: Int, rep: Int) -> Int {
  match sub == rep {
    true  -> 1
    false -> 0
  }
}

// The K = 2 FedAvg merge over the VERIFIED subset: the average of two weights as one
// ARITHMETIC right shift `(a + b) >> 1`, no `/` (debt #51). Even sum → exact. The
// verified count is 2 (a power of two — by the corruption design), so the merge
// divides by the verified count as one shift.
fn merge2(a: Int, b: Int) -> Int = (a + b) >> 1

// The NAIVE merge over ALL K = 4 submissions (including the Byzantine ones): the
// average of four weights as one arithmetic right shift `>> 2` (K = 4 is a power of
// two — division-free). This is the "what statistics would have risked" merge — it
// lands on a DIFFERENT value than the verified merge because the corrupted
// submissions pollute the sum.
fn merge4(a: Int, b: Int, c: Int, d: Int) -> Int = (((a + b) + c) + d) >> 2

// One centralized UNION step over BOTH honest shards' samples at a shared weight —
// `sgd_step(w, dwA + dwB, lr)`, the summed gradient (the tensor_fed FED-2 law). The
// shift is the shards' shift + 1 (the extra halving the K = 2 average applies), so
// continuing from the verified merge converges to the shared optimum. Pure scalar.
fn union_step(w: Int, xA: Int, tA: Int, xB: Int, tB: Int, lr: Int) -> Int {
  let predA = w * xA;
  let predB = w * xB;
  let dwA = Tensor::grad_w(Tensor::dloss(Tensor::err_of(predA, tA)), xA);
  let dwB = Tensor::grad_w(Tensor::dloss(Tensor::err_of(predB, tB)), xB);
  Tensor::sgd_step(w, dwA + dwB, lr)
}

// The two-sample total squared-error loss at a shared weight `w` — zero IFF `w`
// predicts BOTH honest samples exactly (`w = 32`, the shared optimum). The
// post-merge convergence witness. Pure scalar over Tensor's `err_of`/`loss` cores.
fn total_loss(w: Int, xA: Int, tA: Int, xB: Int, tB: Int) -> Int {
  let lA = Tensor::loss(Tensor::err_of(w * xA, tA));
  let lB = Tensor::loss(Tensor::err_of(w * xB, tB));
  lA + lB
}

// ── The memory kernel — the verifiable federation over four shards ─────────────

// RUN THE WHOLE VERIFIABLE FEDERATION into region slices. FOUR shards (K = 4), each
// declaring its work `(x, truth, steps, lr)`, shared init W = 0:
//   shard 0 (HONEST):            x=1, truth=32, steps=1 → 4
//   shard 1 (HONEST):            x=3, truth=96, steps=1 → 36
//   shard 2 (BYZANTINE weights): x=2, truth=64, steps=2 → true 24, SUBMITS 24 + 4 = 28
//   shard 3 (BYZANTINE steps):   x=1, truth=32, declares steps=1 (replay → 4) but
//                                SUBMITS its true TWO-step final 8 (steps-lie)
// The coordinator (this SAME kernel — it does NOT know who is Byzantine) REPLAYS
// each shard's DECLARED `(x, truth, steps, lr)` and stores it in `rep`; the VERDICT
// is `submitted == replayed` per shard. The VERIFIED merge is the VERDICT-MASKED
// average over the passing subset (`Σ verd·sub`, count `Σ verd`), a shift by 1 since
// the verified count is 2 (a power of two). The NAIVE merge averages ALL FOUR. Then
// POST-MERGE union training (over the two honest samples) converges from the
// verified merge to the optimum. Writes: `sub`/`rep`/`verd` (4 lanes each), `agg`
// (`[vcount, vmerge, nmerge, post_w, post_loss, replay_steps]`). Deterministic and
// replay-exact. The while<4> masked-sum bound is exactly K; the while<64> post-merge
// bound is ~21× the 3-step convergence horizon (the tensor_fed shape).
fn run_federation(sub: Region, rep: Region, verd: Region, agg: Region, lr: Int) -> Unit {
  // ── SUBMISSIONS — each shard's OWN computation (honest, or hand-corrupted). ──
  put(sub, 0::usize, train_n(0, 1, 32, 1::usize, lr));       // s0 honest: 4
  put(sub, 1::usize, train_n(0, 3, 96, 1::usize, lr));       // s1 honest: 36
  put(sub, 2::usize, train_n(0, 2, 64, 2::usize, lr) + 4);   // s2 wrong-weights: 24 + 4 = 28 (in [4,36])
  put(sub, 3::usize, train_n(0, 1, 32, 2::usize, lr));       // s3 steps-lie: 2-step final 8 (declares 1)
  // ── REPLAYS — the coordinator re-runs each shard's DECLARED (x, truth, steps). ──
  put(rep, 0::usize, train_n(0, 1, 32, 1::usize, lr));       // 4
  put(rep, 1::usize, train_n(0, 3, 96, 1::usize, lr));       // 36
  put(rep, 2::usize, train_n(0, 2, 64, 2::usize, lr));       // 24  (declared 2 steps)
  put(rep, 3::usize, train_n(0, 1, 32, 1::usize, lr));       // 4   (declared 1 step)
  // ── VERDICTS — submitted bit-equals replayed? (1 verified / 0 Byzantine.) ──
  put(verd, 0::usize, verdict(lane(sub, 0::usize), lane(rep, 0::usize)));   // 1
  put(verd, 1::usize, verdict(lane(sub, 1::usize), lane(rep, 1::usize)));   // 1
  put(verd, 2::usize, verdict(lane(sub, 2::usize), lane(rep, 2::usize)));   // 0
  put(verd, 3::usize, verdict(lane(sub, 3::usize), lane(rep, 3::usize)));   // 0
  // ── VERIFIED merge over the VERDICT-MASKED subset — the verdict (0/1) masks each
  //    submission into the sum, so only VERIFIED shards contribute (a masked fold,
  //    division-free). The verified count is 2 (a power of two → shift 1). ──
  let mut vsum: Int = 0;
  let mut vcount: Int = 0;
  let mut i: usize = 0::usize;
  while<4> i < 4::usize {
    let v = lane(verd, i);
    vsum with mut vsum + (lane(sub, i) * v);
    vcount with mut vcount + v;
    i with mut i + 1::usize;
  }
  let vmerge = vsum >> 1;                     // count == 2 (a power of two) → shift 1
  // ── NAIVE merge over ALL FOUR submissions (K = 4 → shift 2). ──
  let nmerge = merge4(lane(sub, 0::usize), lane(sub, 1::usize), lane(sub, 2::usize), lane(sub, 3::usize));
  // ── POST-MERGE — continue union training (both honest samples) from vmerge. ──
  let mut w: Int = vmerge;
  let mut k: usize = 0::usize;
  while<64> k < 64::usize {
    w with mut union_step(w, 1, 32, 3, 96, 5);
    k with mut k + 1::usize;
  }
  let ploss = total_loss(w, 1, 32, 3, 96);
  // ── Replay cost (CCR): Σ of the four declared step counts, closed-form. ──
  let rsteps = ((1 + 1) + 2) + 1;             // 5
  put(agg, 0::usize, vcount);                 // 2
  put(agg, 1::usize, vmerge);                 // 20
  put(agg, 2::usize, nmerge);                 // 19
  put(agg, 3::usize, w);                      // 32
  put(agg, 4::usize, ploss);                  // 0
  put(agg, 5::usize, rsteps);                 // 5
}
