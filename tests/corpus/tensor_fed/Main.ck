// tensor_fed — the "Federated Averaging" stone: the COMPOSITION proof-of-life of
// CkLang's AI substrate. The thesis (owner-ratified): if training splits into
// shards and the weights GLUE back together, you have Federated Averaging — and
// in CkLang's linear, fixed-point regime the glue is EXACT and BIT-DETERMINISTIC,
// which a float pipeline structurally cannot offer. This is the sibling of
// tensor_train (ONE neuron LEARNS `y = 2x`) and tensor_race (that recipe raced
// for its systems integrity); here the SAME recipe is split across K = 2
// heterogeneous shards, trained apart, and merged — and the merge is proved to
// reproduce, to the bit, the equivalent centralized run.
//
// ─── FEDERATED AVERAGING, IN ONE BREATH ───────────────────────────────────────
// FedAvg glues the WEIGHTS: each shard trains a copy of the model on its own data
// for K local steps, then a coordinator AVERAGES the copies into one model. It is
// NOT an output ensemble (averaging predictions), and NOT parts/mixture-of-experts
// (each shard owning a slice of one bigger model): it is the SAME model, trained
// in parallel on partitioned data, folded back by averaging the parameters. In
// the LINEAR regime with K = 1 local step, one round of FedAvg is exactly one step
// of centralized SGD over the pooled batch (FedSGD) — the identity this stone
// proves to the bit. Past that (K > 1 local steps, or a nonlinearity between the
// weights and the loss) the shards DRIFT and the identity is only approximate;
// we claim exactness ONLY for the constructed linear, single-local-step schedule.
//
// ─── THE MODEL & THE NUMERIC DESIGN (deterministic, worked by hand) ───────────
// Both shards train the length-1 linear neuron `pred = W·x` at fixed-point scale
// S = 16 toward the SHARED optimum slope 2, i.e. `W* = 2·S = 32` (at which
// `pred = 32·x = 2·x·S = truth` for EVERY sample). They share the initialization
// `W = 0` and the identical update rule. The data is HETEROGENEOUS:
//
//   shard A: x = 1, truth = 2·1·S = 32
//   shard B: x = 3, truth = 2·3·S = 96
//
// One local step is the full four-kernel recipe over Region tensors (dot →
// dloss → backward_dot → sgd_update): `dw = 2·err·x` (err = W·x − truth), update
// `W := W − (dw >> lr_shift)`. The learning rate is a RIGHT SHIFT, never a divide
// (debt #51). Because `dw` scales with x² (`dw = 2·(W·x − truth)·x`), shard B's
// effective step is 9× shard A's — so shard B needs a SMALLER rate to stay
// stable: with `lr_shift = 4` (rate 1/16) the residual multiplier is
// `1 − 2·(1/16)·x²`, i.e. 0.875 for A (x²=1) and −0.125 for B (x²=9) — BOTH
// converge; a coarser shift (e.g. 2, as tensor_train uses for x=1) would DIVERGE
// shard B (multiplier −3.5). So `lr_shift = 4` for both shards.
//
// ─── THE SHARDS AFTER ONE LOCAL STEP (K = 1, stopped PRE-convergence) ─────────
// From `W = 0`, one step (all shifts EXACT — the gradients divide the shift):
//
//   shard A:  dw = 2·(0·1 − 32)·1 = −64;  −64 >> 4 = −4;  W := 0 − (−4) = 4
//   shard B:  dw = 2·(0·3 − 96)·3 = −576; −576 >> 4 = −36; W := 0 − (−36) = 36
//
// So `wA = 4`, `wB = 36` — they GENUINELY DIFFER, and NEITHER is the optimum 32
// (shard B would reach 32 at its 2nd step, shard A at its 15th; we stop both at
// step 1). The claim below is therefore not vacuous.
//
// ─── THE MERGE, AND WHAT IT EQUALS (composition-exactness, FED-1) ─────────────
// The K = 2 FedAvg merge is the average `merged = (wA + wB) >> 1 = (4+36)>>1 = 20`
// (sum 40 is EVEN, so the `>> 1` is exact). The EQUIVALENT CENTRALIZED run is a
// SINGLE union step from `W = 0` — the summed gradient of both samples at the
// SHARED weight, at the shards' shift + 1 (the extra halving the average applies):
//
//   dwA = −64,  dwB = −576,  Σ = −640;  −640 >> 5 = −20;  Wc := 0 − (−20) = 20
//
// merged (20) BIT-EQUALS centralized (20). Two DIFFERENT computations — average
// of two INDEPENDENT shard orbits vs one summed-gradient orbit — land on the same
// bits. That is the composition-exactness the linear algebra predicts:
// `(b_A + b_B)/2 = lr·(xA·tA + xB·tB) = centralized-at-half-rate`. TRUNCATION
// SENSITIVITY (stated honestly): the identity is EXACT here because (i) the schedule
// is K = 1 local step (K > 1 drifts — client drift is real and NOT claimed), and
// (ii) at these constants the sum `wA + wB` is even and every gradient divides its
// shift, so NO floor loss occurs. At an odd sum the `>> 1` would floor toward −∞ and
// the two paths could part by 1; the claim's scope is EXACTLY this constructed
// schedule, not "all iteration counts."
//
// ─── POST-MERGE CONVERGENCE (the merge did not poison the optimum, FED-2) ─────
// Continue from `merged = 20` with the union step (summed gradient, shift 5):
//
//   W=20: Σ = 20·1²·2 −64 + ... → dwA+dwB = −240; −240>>5 = −8;  W := 28
//   W=28: dwA+dwB = −80;  −80 >>5 = −3;  W := 31
//   W=31: dwA+dwB = −20;  −20 >>5 = −1;  W := 32
//   W=32: dwA+dwB =   0;    0 >>5 =  0;  W := 32   (fixed point — total loss 0)
//
// So `20 → 28 → 31 → 32`, converged EXACTLY in 3 union steps; total loss
// `loss(32·1−32) + loss(32·3−96) = 0`. The federated merge landed on a point the
// shared optimum is reachable from — federation did not corrupt convergence.
//
// ─── THE RUN (`fn main`, the exit-42 proof chain) ─────────────────────────────
//   1. carves ONE region into two REPLICA blocks (128 B each: shard A @ +0,
//      shard B @ +64, both 64-B tensor slices) and a results slice;
//   2. runs the shard-train-merge PIPELINE over BOTH replicas (DV-4: the whole
//      pipeline replicated over separate region slices), one local step per shard;
//   3. merges replica 0 (`merged`), computes the centralized single step
//      (`cen`), and asserts `merged == cen` (composition-exactness);
//   4. bit-compares replica 0 vs replica 1 word-for-word (shard weights + merged)
//      — DV-4 composition determinism == 0;
//   5. runs the post-merge union loop from `merged` and asserts it reaches
//      `W = 32`, total loss 0;
//   6. emits fed.results (the stable byte layout below);
//   Exit 42 iff every check holds; a distinct code (10..19) names the FIRST
//   failing check via the `first` fold.
//
// ─── THE RESULTS FILE ─────────────────────────────────────────────────────────
// The measurements ship as raw little-endian `Int` words to "fed.results" via the
// per-emit fd discipline (`openat` O_WRONLY|O_CREAT|O_TRUNC = 577, mode 420 →
// `write_bytes` → `close`, the Meta.ck shape). ONE write ships 12 words (96 bytes);
// the layout is STABLE and parsed by byte offset from the host side. UNLIKE
// tensor_race, EVERY word here is deterministic (no timing / no statm) — so the
// runner byte-compares the WHOLE file across separate invocations (DV-2-for-fed):
//
//   offset  word  field
//   ─────────────────────────────────────────────────────────────────────────
//   [0]      0    shard A weight after one local step (wA  = 4)   [replica 0]
//   [8]      1    shard B weight after one local step (wB  = 36)
//   [16]     2    merged weight  (wA + wB) >> 1        (= 20)
//   [24]     3    centralized weight, single union step from 0 (= 20)
//   [32]     4    post-merge final weight              (= 32, the optimum)
//   [40]     5    post-merge final total loss          (= 0)
//   [48]     6    replica 1 shard A weight             (= 4)      [replica 1]
//   [56]     7    replica 1 shard B weight             (= 36)
//   [64]     8    replica 1 merged weight              (= 20)
//   [72]     9    K (shards)                           (= 2)
//   [80]    10    lr_shift (shards)                    (= 4)
//   [88]    11    lr_shift (union / centralized)       (= 5)
//
// Words 0..8 are the trained state (replica 0 + replica 1); words 9..11 are the
// federation constants. All 12 are the same on every invocation by design.
//
// THE NATIVE TESTS live in Probes.ck: the PURE halves — the merge algebra (the
// signed / odd-sum floor of `(a+b)>>1`), the by-hand shard trajectories, the
// composition-exactness identity at the chosen constants, the post-merge
// convergence replayed as a scalar fold, and the verdict atoms — asserted through
// CkLang's own `test fn` surface. The memory kernels stay under `fn main` (a
// `test fn` cannot acquire or touch memory — the wall follows the call graph).

mod Main

// The PURE cores — the merge algebra, the shard/union step arithmetic, the total
// loss, and the verdict/fold atoms — live in the `Fed` module (Fed.ckh/.ck) so
// BOTH this file (which runs the recipe over regions) and Probes.ck (which
// asserts the arithmetic) call the one definition.

// ── Region helpers ──
fn put(r: Region, off: usize, v: Int) -> Unit = Floor::store::<Int>(Floor::address_at(r, off), v)
fn get(r: Region, off: usize) -> Int = Floor::load::<Int>(Floor::address_at(r, off))

// ── The replica geometry: one replica block is two 64-byte shard slices ──
// shard A @ +0, shard B @ +64. Each shard slice: w@0 · x@8 · dw@16 · dx@24 ·
// pred@32 · truth@40 (the tensor_train / tensor_race lane map).
fn shard_slice(rep: Region, which: usize) -> Region = Alloc::slice(rep, which * 64::usize, 64::usize)

// Initialize one shard's tensors: weight WRONG (W = 0), its input `x`, its target.
fn init_shard(s: Region, x: Int, truth: Int) -> Unit {
  put(s, 0::usize, 0);
  put(s, 8::usize, x);
  put(s, 40::usize, truth);
}

// One SHARD local step over Region tensors — the four-kernel recipe (RouteParser
// §7: each Region-kernel call is its own statement, no two-region call in one
// dense expression). Forward `dot`, upstream `dloss(err_of(pred, truth))`,
// backward `backward_dot`, update `sgd_update` (the shift is the learning rate).
fn local_step(s: Region, truth: Int, lr: Int) -> Unit {
  let w  = Alloc::slice(s, 0::usize, 8::usize);
  let xr = Alloc::slice(s, 8::usize, 8::usize);
  let dw = Alloc::slice(s, 16::usize, 8::usize);
  let dx = Alloc::slice(s, 24::usize, 8::usize);
  let pred = Tensor::dot(w, xr, 1::usize);
  let dy = Tensor::dloss(Tensor::err_of(pred, truth));
  Tensor::backward_dot(w, xr, dy, dw, dx, 1::usize);
  Tensor::sgd_update(w, dw, 1::usize, lr);
}

// The shard-train PIPELINE over one replica block: init BOTH heterogeneous shards
// WRONG (W = 0), run ONE local step each (K = 1, stopped pre-convergence). The
// merge is computed by the caller from the two trained weights.
fn run_pipeline(rep: Region) -> Unit {
  let sA = shard_slice(rep, 0::usize);
  let sB = shard_slice(rep, 1::usize);
  init_shard(sA, 1, 32);
  init_shard(sB, 3, 96);
  local_step(sA, 32, 4);
  local_step(sB, 96, 4);
}

// ── DV-4: word-for-word replica comparison ──
// Compare word `off` of two regions: 0 when identical, 1 when they differ (two
// separate loads then compare — no two-region call inside one expression).
fn word_eq(a: Region, b: Region, off: usize) -> Int {
  let av = get(a, off);
  let bv = get(b, off);
  match av == bv {
    true  -> 0
    false -> 1
  }
}

fn main() -> Int {
  let base = Alloc::os_acquire(65536::usize);
  // Region map (all up-front): replica 0 @ 0..128, replica 1 @ 128..256,
  // results @ 256..352 (96 B / 12 words).
  let rep0 = Alloc::slice(base, 0::usize, 128::usize);
  let rep1 = Alloc::slice(base, 128::usize, 128::usize);
  let results = Alloc::slice(base, 256::usize, 96::usize);

  // ── Train + merge, replicated over TWO separate region blocks (DV-4). ──
  run_pipeline(rep0);
  run_pipeline(rep1);

  // Replica 0's trained shard weights and their FedAvg merge.
  let sA0 = shard_slice(rep0, 0::usize);
  let sB0 = shard_slice(rep0, 1::usize);
  let wA = get(sA0, 0::usize);            // 4
  let wB = get(sB0, 0::usize);            // 36
  let merged = Fed::merge2(wA, wB);       // (4 + 36) >> 1 = 20

  // The equivalent CENTRALIZED run: a single union step from W = 0 at shift 5.
  let cen = Fed::union_step(0, 1, 32, 3, 96, 5);   // 20

  // Replica 1's trained state (DV-4 partner) and its merge.
  let sA1 = shard_slice(rep1, 0::usize);
  let sB1 = shard_slice(rep1, 1::usize);
  let wA1 = get(sA1, 0::usize);           // 4
  let wB1 = get(sB1, 0::usize);           // 36
  let merged1 = Fed::merge2(wA1, wB1);    // 20

  // DV-4: the whole pipeline is bit-identical across the two replicas — the two
  // shard weights word-for-word, and the two merged values.
  let d_wA = word_eq(sA0, sA1, 0::usize);
  let d_wB = word_eq(sB0, sB1, 0::usize);
  let d_m  = match merged == merged1 { true -> 0  false -> 1 };
  let dv4  = Fed::first(d_wA, Fed::first(d_wB, d_m));   // 0 iff every word matched

  // ── POST-MERGE convergence: continue from `merged` with the union step. ──
  // The while<64> bound is exact (k = 0..63) — ~21× the 3-step convergence
  // horizon; at the fixed point W = 32 the union step is the identity.
  let mut w: Int = merged;
  let mut k: usize = 0::usize;
  while<64> k < 64::usize {
    w with mut Fed::union_step(w, 1, 32, 3, 96, 5);
    k with mut k + 1::usize;
  }
  let post_w = w;                                      // 32
  let post_loss = Fed::total_loss(post_w, 1, 32, 3, 96);   // 0

  // ── Emit fed.results (per-emit fd discipline; every word deterministic). ──
  put(results, 0::usize, wA);
  put(results, 8::usize, wB);
  put(results, 16::usize, merged);
  put(results, 24::usize, cen);
  put(results, 32::usize, post_w);
  put(results, 40::usize, post_loss);
  put(results, 48::usize, wA1);
  put(results, 56::usize, wB1);
  put(results, 64::usize, merged1);
  put(results, 72::usize, Fed::k_shards());
  put(results, 80::usize, 4);
  put(results, 88::usize, 5);
  let fd = Floor::openat(-100, "fed.results\0"::String, 577, 420);
  Floor::write_bytes(fd, results, 96);
  Floor::close(fd);

  Alloc::os_release(base);

  // ── The verdict fold — first failing check names itself (10..19), else 42. ──
  let v0 = Fed::req(wA == 4, 10);                       // shard A learned its local weight 4
  let v1 = Fed::first(v0, Fed::req(wB == 36, 11));      // shard B learned its local weight 36
  let v2 = Fed::first(v1, Fed::differ(wA, wB, 12));     // the shards GENUINELY differ (heterogeneous)
  let v3 = Fed::first(v2, Fed::req(merged == 20, 13));  // the FedAvg merge value (4+36)>>1 = 20
  let v4 = Fed::first(v3, Fed::req(cen == 20, 14));     // the centralized single-step value = 20
  let v5 = Fed::first(v4, Fed::req(merged == cen, 15)); // FED-1: composition-exactness (bit-equal)
  let v6 = Fed::first(v5, Fed::differ(merged, 32, 16)); // the merge is PRE-convergence (not the optimum)
  let v7 = Fed::first(v6, Fed::req(dv4 == 0, 17));      // DV-4: the two pipeline replicas bit-identical
  let v8 = Fed::first(v7, Fed::req(post_w == 32, 18));  // FED-2: post-merge converges to W = 32
  let v  = Fed::first(v8, Fed::req(post_loss == 0, 19));// FED-2: post-merge total loss is exactly 0
  match v == 0 {
    true  -> 42
    false -> v
  }
}
