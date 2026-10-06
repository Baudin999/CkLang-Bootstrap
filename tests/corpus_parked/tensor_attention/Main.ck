// tensor_attention — the "attention stair" stone: HARD (argmax) single-head
// attention over the matmul substrate, integer-native. NO softmax, NO exp, NO
// normalization, NO division anywhere — every op is add/sub/mul/shift/compare/
// load/store (the owner's integer-native mandate, plan_training.md §5/§7). Scores
// are ONE `Tensor::matmul` with K transposed by a stride swap (the free
// transpose — reuse, not a new kernel); selection is `argmax_row` (first-max-wins);
// output is `gather_rows`; the backward, selection held CONSTANT, is
// `scatter_add_rows` (`dV[sel] += dO`), which makes a non-selected V row's
// gradient EXACTLY zero — an integer bit-fact, not an epsilon. All CkLang over
// `Tensor.ck` + `Alloc`, fixed-point `Int` lanes, one up-front region, no float,
// no `/` (the learning rate is a RIGHT SHIFT).
//
// ─── THE FORWARD, BY HAND (ATT-1) ─────────────────────────────────────────────
// M=3 queries, N=3 keys, d=2, dv=2, small distinct integers:
//
//   Q = | 3 0 |     K = | 2 1 |     V = | 10 11 |
//       | 0 3 |         | 1 2 |         | 20 21 |
//       | 2 2 |         | 1 1 |         | 30 31 |
//
// SCORES  S[i,j] = Q[i]·K[j]  = Q · Kᵀ  (matmul, K's stride pair swapped):
//   S = | 6 3 3 |     S[0,0]=3·2+0·1=6  S[0,1]=3·1+0·2=3  S[0,2]=3·1+0·1=3
//       | 3 6 3 |     S[1,0]=0·2+3·1=3  S[1,1]=0·1+3·2=6  S[1,2]=0·1+3·1=3
//       | 6 6 4 |     S[2,0]=2·2+2·1=6  S[2,1]=2·1+2·2=6  S[2,2]=2·1+2·1=4
//
// SELECTION  sel[i] = argmax_j S[i,j], FIRST-MAX-WINS (strict `>` replaces):
//   sel[0] = 0  (6 > 3, 3)                      row 0 confident
//   sel[1] = 1  (6 > 3, 3)                      row 1 confident
//   sel[2] = 0  (S[2,0]=6, S[2,1]=6 — A TIE; 6 is NOT > 6, so the EARLIER index
//               0 wins; S[2,2]=4 < 6)           row 2 the DELIBERATE TIE row
//
// MARGIN  m_i = S[i,sel[i]] − max_{j≠sel[i]} S[i,j]  (δ = 1, "confident"):
//   m_0 = 6 − max(3,3) = 3  ≥ δ   confident
//   m_1 = 6 − max(3,3) = 3  ≥ δ   confident
//   m_2 = 6 − max(6,4) = 0  = 0   the tie's margin is exactly 0 — the ambiguity
//                                 signal: selection is deterministic but NOT
//                                 confident (the margin flags it).
//
// OUTPUT  O[i,·] = V[sel[i],·]  (gather):
//   O = | 10 11 |   (V row 0)
//       | 20 21 |   (V row 1)
//       | 10 11 |   (V row 0 again — query 2 routes to the same key)
//
// ─── THE SPARSE-ROUTING BACKWARD, BY HAND (ATT-2) ─────────────────────────────
// Hard attention's backward (selection CONSTANT, the piecewise-constant regime):
// dV[sel[i]] += dO[i]; every NON-selected V row's gradient is EXACTLY zero.
// Upstream (chosen distinct) dO = [[1,2],[3,4],[5,6]], sel = [0,1,0]:
//
//   ZERO-INIT dV, scatter-add → the PURE gradient:
//     dV[0] = dO[0] + dO[2] = [1,2]+[5,6] = [6,8]   (row 0 selected by q0 AND q2 —
//                                                    scatter-ADD accumulates)
//     dV[1] = dO[1]         = [3,4]
//     dV[2] = [0,0]                                  ← EXACTLY zero: never selected
//
//   SENTINEL-INIT dV = [[900,901],[910,911],[920,921]], scatter-add → the
//   BIT-UNCHANGED proof (float autodiff cannot state this):
//     dV[0] = [900+6, 901+8]   = [906,909]   (sentinel + routed gradient)
//     dV[1] = [910+3, 911+4]   = [913,915]
//     dV[2] = [920,921]                       ← sentinel SURVIVES, bit-for-bit:
//                                              the unselected row is untouched.
//
// ─── THE TRAINING, BY HAND — THE ATTENTION SUBSTRATE LEARNS V (ATT-3) ──────────
// Freeze Q, K (selection FIXED at sel = [0,1,0], hand-known); train V by SGD on
// the squared-error loss of O against a target T. lr = 1/8 (RIGHT SHIFT 3).
//   V init  = [[10,11],[20,21],[30,31]]
//   T       = [[40,50],[60,70],[40,50]]   (T[2]=T[0]: query 2 shares V[0]'s target,
//                                          so V[0] has one consistent goal)
// Objective L = Σ_i Σ_c (O[i,c] − T[i,c])², O[i]=V[sel[i]] so O[0]=O[2]=V[0]:
//   L0 = 2·((10−40)²+(11−50)²) + ((20−60)²+(21−70)²)
//      = 2·(900+1521) + (1600+2401) = 4842 + 4001 = 8843
//
// ONE STEP (shift 3), dO = 2(O−T), dV[sel] += dO (V[0] gets dO[0]+dO[2] = 4·err):
//   dV[0]=[−120,−156]  V[0]-=dV[0]>>3=[−15,−20]  → V[0]=[25,31]   (e=[−15,−19])
//   dV[1]=[ −80, −98]  V[1]-=dV[1]>>3=[−10,−13]  → V[1]=[30,34]   (e=[−30,−36])
//   dV[2]=[   0,   0]  V[2] UNCHANGED = [30,31]                    (never routed)
//   L1 = 2·((−15)²+(−19)²) + ((−30)²+(−36)²) = 2·586 + 2196 = 3368
//   L0 = 8842 > L1 = 3368 — strict decrease (the attention substrate learns).
//
// CONVERGES EXACTLY: shift 3 (2³=8 ≥ both routing factors 4 and 2), so the
// arithmetic-shift floor never overshoots and the last −1 step lands V exactly on
// T. After the loop: V[0]=[40,50], V[1]=[60,70], V[2]=[30,31] (UNMOVED), Lf = 0.
//   The routed rows converge; the un-routed row V[2] never moves — both asserted.
//
// ─── THE RUN (`fn main`, the exit-42 proof chain) ─────────────────────────────
//   1. carves ONE 65536-byte region into Q,K,S,sel,V,O; the backward-probe block
//      (dOb, dVz zero-init, dVs sentinel-init); the training block (Vt,Tt,Ot,dOt,
//      dVt); and the results slice;
//   2. scores S := Q·Kᵀ (matmul, K swapped), checked vs the hand table (ATT-1);
//   3. sel := argmax_rows(S) (first-max-wins), checked incl. the tie row (ATT-1);
//   4. margins from S via `max2`, checked incl. the δ semantics + tie=0 (ATT-1);
//   5. O := gather(V, sel), checked vs the hand table (ATT-1);
//   6. backward twice — zero-init (pure gradient, non-selected EXACTLY 0) and
//      sentinel-init (non-selected BIT-UNCHANGED) — both checked (ATT-2);
//   7. train Vt: L0, one step → L1, assert L0>L1; loop to convergence; assert
//      Lf=0, routed rows at target, un-routed V[2] bit-unchanged (ATT-3);
//   8. emits attention.results (the stable byte layout below).
//   Exit 42 iff every hand value matches; a distinct code (10..19) names the FIRST
//   failing check (`Att::first`/`bad`, the proof-chain fold).
//
// ─── THE RESULTS FILE ─────────────────────────────────────────────────────────
// Raw little-endian `Int` words to "attention.results" via the per-emit fd
// discipline (`openat` O_WRONLY|O_CREAT|O_TRUNC=577, mode 420 → `write_bytes` →
// `close`, the Meta.ck shape). ONE write ships 20 words (160 bytes); every word is
// deterministic (no timing) — so the runner byte-compares the WHOLE file across
// separate invocations (DV-2-for-attention):
//
//   offset  word  field
//   ─────────────────────────────────────────────────────────────────────────
//   [0..64)   0..8   S[0,0..2], S[1,0..2], S[2,0..2]   (the 9 scores)
//   [72]      9      sel[0]                              (= 0)
//   [80]     10      sel[1]                              (= 1)
//   [88]     11      sel[2]  (the tie row)               (= 0)
//   [96]     12      margin[0]                           (= 3)
//   [104]    13      margin[1]                           (= 3)
//   [112]    14      margin[2] (the tie — ambiguity)     (= 0)
//   [120]    15      O[0,0]  (output cell, = V[0][0])    (= 10)
//   [128]    16      O[1,0]  (output cell, = V[1][0])    (= 20)
//   [136]    17      post-training loss Lf               (= 0)
//   [144]    18      routed   V cell Vt[0][0] (moved)    (= 40)
//   [152]    19      un-routed V cell Vt[2][0] (unmoved) (= 30)

mod Main

fn main() -> Int {
  let region = Alloc::os_acquire(65536::usize);
  // ── Forward / selection tensors. ──
  let q   = Alloc::slice(region, 0::usize, 48::usize);    // Q  3×2 row-major (rs=16, cs=8)
  let k   = Alloc::slice(region, 48::usize, 48::usize);   // K  3×2 row-major (rs=16, cs=8)
  let s   = Alloc::slice(region, 96::usize, 72::usize);   // S  3×3 (rs=24, cs=8)
  let sel = Alloc::slice(region, 168::usize, 24::usize);  // sel 3 lanes
  let v   = Alloc::slice(region, 192::usize, 48::usize);  // V  3×2
  let o   = Alloc::slice(region, 240::usize, 48::usize);  // O  3×2 (forward gather)
  // ── Backward-probe block (independent upstream dO). ──
  let dob = Alloc::slice(region, 288::usize, 48::usize);  // dO 3×2 (distinct)
  let dvz = Alloc::slice(region, 336::usize, 48::usize);  // dV zero-init
  let dvs = Alloc::slice(region, 384::usize, 48::usize);  // dV sentinel-init
  // ── Training block (fresh V copy, frozen sel reused). ──
  let vt  = Alloc::slice(region, 432::usize, 48::usize);  // V-train 3×2
  let tt  = Alloc::slice(region, 480::usize, 48::usize);  // target  3×2
  let ot  = Alloc::slice(region, 528::usize, 48::usize);  // O-train 3×2
  let dot = Alloc::slice(region, 576::usize, 48::usize);  // dO-train 3×2
  let dvt = Alloc::slice(region, 624::usize, 48::usize);  // dV-train 3×2
  // ── The results slice. ──
  let results = Alloc::slice(region, 672::usize, 160::usize);

  // Q = [[3,0],[0,3],[2,2]] ; K = [[2,1],[1,2],[1,1]] ; V = [[10,11],[20,21],[30,31]].
  Att::put(q, 0::usize, 3); Att::put(q, 1::usize, 0); Att::put(q, 2::usize, 0);
  Att::put(q, 3::usize, 3); Att::put(q, 4::usize, 2); Att::put(q, 5::usize, 2);
  Att::put(k, 0::usize, 2); Att::put(k, 1::usize, 1); Att::put(k, 2::usize, 1);
  Att::put(k, 3::usize, 2); Att::put(k, 4::usize, 1); Att::put(k, 5::usize, 1);
  Att::put(v, 0::usize, 10); Att::put(v, 1::usize, 11); Att::put(v, 2::usize, 20);
  Att::put(v, 3::usize, 21); Att::put(v, 4::usize, 30); Att::put(v, 5::usize, 31);

  // (2) SCORES: S := Q·Kᵀ — ONE matmul, K's stride pair SWAPPED (8,16 vs 16,8).
  Tensor::matmul(q, k, s, 3::usize, 2::usize, 3::usize, 16::usize, 8::usize, 8::usize, 16::usize, 24::usize, 8::usize);

  // (3) SELECTION: sel := argmax per row (first-max-wins).
  Tensor::argmax_rows(s, sel, 3::usize, 3::usize, 24::usize, 8::usize);

  // (5) OUTPUT: O := gather(V, sel).
  Tensor::gather_rows(v, sel, o, 3::usize, 2::usize, 16::usize, 8::usize, 16::usize, 8::usize);

  // (4) MARGINS: m_i = S[i,sel[i]] − max2(the two non-selected scores), from S lanes.
  //     sel = [0,1,0] (hand-known): best cols are lanes 0, 4, 6 respectively.
  let margin0 = Att::lane(s, 0::usize) - Tensor::max2(Att::lane(s, 1::usize), Att::lane(s, 2::usize));
  let margin1 = Att::lane(s, 4::usize) - Tensor::max2(Att::lane(s, 3::usize), Att::lane(s, 5::usize));
  let margin2 = Att::lane(s, 6::usize) - Tensor::max2(Att::lane(s, 7::usize), Att::lane(s, 8::usize));

  // (6) BACKWARD — sparse routing. Upstream dO = [[1,2],[3,4],[5,6]].
  Att::put(dob, 0::usize, 1); Att::put(dob, 1::usize, 2); Att::put(dob, 2::usize, 3);
  Att::put(dob, 3::usize, 4); Att::put(dob, 4::usize, 5); Att::put(dob, 5::usize, 6);
  //   zero-init → pure gradient (non-selected row EXACTLY zero):
  Tensor::fill(dvz, 6::usize, 0);
  Tensor::scatter_add_rows(dob, sel, dvz, 3::usize, 2::usize, 16::usize, 8::usize, 16::usize, 8::usize);
  //   sentinel-init → non-selected row BIT-UNCHANGED:
  Att::put(dvs, 0::usize, 900); Att::put(dvs, 1::usize, 901); Att::put(dvs, 2::usize, 910);
  Att::put(dvs, 3::usize, 911); Att::put(dvs, 4::usize, 920); Att::put(dvs, 5::usize, 921);
  Tensor::scatter_add_rows(dob, sel, dvs, 3::usize, 2::usize, 16::usize, 8::usize, 16::usize, 8::usize);

  // (7) TRAINING: freeze sel, train Vt against Tt. lr = shift 3.
  Att::put(vt, 0::usize, 10); Att::put(vt, 1::usize, 11); Att::put(vt, 2::usize, 20);
  Att::put(vt, 3::usize, 21); Att::put(vt, 4::usize, 30); Att::put(vt, 5::usize, 31);
  Att::put(tt, 0::usize, 40); Att::put(tt, 1::usize, 50); Att::put(tt, 2::usize, 60);
  Att::put(tt, 3::usize, 70); Att::put(tt, 4::usize, 40); Att::put(tt, 5::usize, 50);
  // L0: gather O, sum squared error.
  Tensor::gather_rows(vt, sel, ot, 3::usize, 2::usize, 16::usize, 8::usize, 16::usize, 8::usize);
  let loss0 = Tensor::sse(ot, tt, 6::usize);                  // 8843
  // one step → L1.
  Att::train_step(vt, tt, sel, ot, dot, dvt, 3::usize, 2::usize, 3);
  Tensor::gather_rows(vt, sel, ot, 3::usize, 2::usize, 16::usize, 8::usize, 16::usize, 8::usize);
  let loss1 = Tensor::sse(ot, tt, 6::usize);                  // 3368
  // loop to convergence (64 more steps — no-ops after it lands; no overshoot).
  let mut step: usize = 0::usize;
  while<64> step < 64::usize {
    Att::train_step(vt, tt, sel, ot, dot, dvt, 3::usize, 2::usize, 3);
    step with mut step + 1::usize;
  }
  // final loss + the routed / un-routed witnesses.
  Tensor::gather_rows(vt, sel, ot, 3::usize, 2::usize, 16::usize, 8::usize, 16::usize, 8::usize);
  let lossf = Tensor::sse(ot, tt, 6::usize);                  // 0

  // ── Read every verdict value into locals BEFORE release (the Fed law — the
  //    fold and results read only locals; the region is freed below). ──
  let se0 = Att::lane(sel, 0::usize);  let se1 = Att::lane(sel, 1::usize);  let se2 = Att::lane(sel, 2::usize);
  let o00 = Att::lane(o, 0::usize);    let o10 = Att::lane(o, 2::usize);   // O[0,0]=10, O[1,0]=20
  let vt00 = Att::lane(vt, 0::usize);  let vt01 = Att::lane(vt, 1::usize); // routed V[0] → [40,50]
  let vt10 = Att::lane(vt, 2::usize);  let vt11 = Att::lane(vt, 3::usize); // routed V[1] → [60,70]
  let vt20 = Att::lane(vt, 4::usize);  let vt21 = Att::lane(vt, 5::usize); // un-routed V[2] = [30,31]

  // ── The check folds (each names its failure code). ──
  let c_scores = Att::first(Att::bad(Att::lane(s, 0::usize), 6, 10),
                 Att::first(Att::bad(Att::lane(s, 1::usize), 3, 10),
                 Att::first(Att::bad(Att::lane(s, 2::usize), 3, 10),
                 Att::first(Att::bad(Att::lane(s, 3::usize), 3, 10),
                 Att::first(Att::bad(Att::lane(s, 4::usize), 6, 10),
                 Att::first(Att::bad(Att::lane(s, 5::usize), 3, 10),
                 Att::first(Att::bad(Att::lane(s, 6::usize), 6, 10),
                 Att::first(Att::bad(Att::lane(s, 7::usize), 6, 10),
                            Att::bad(Att::lane(s, 8::usize), 4, 10)))))))));
  let c_sel = Att::first(Att::bad(se0, 0, 11),
              Att::first(Att::bad(se1, 1, 11),
                         Att::bad(se2, 0, 11)));
  //   margins: exact values AND the δ semantics (confident rows > 0, tie == 0).
  let c_margin = Att::first(Att::bad(margin0, 3, 12),
                 Att::first(Att::bad(margin1, 3, 12),
                 Att::first(Att::bad(margin2, 0, 12),
                 Att::first(Att::bad_gt(margin0, 0, 12),
                            Att::bad_gt(margin1, 0, 12)))));
  let c_gather = Att::first(Att::bad(Att::lane(o, 0::usize), 10, 13),
                 Att::first(Att::bad(Att::lane(o, 1::usize), 11, 13),
                 Att::first(Att::bad(Att::lane(o, 2::usize), 20, 13),
                 Att::first(Att::bad(Att::lane(o, 3::usize), 21, 13),
                 Att::first(Att::bad(Att::lane(o, 4::usize), 10, 13),
                            Att::bad(Att::lane(o, 5::usize), 11, 13))))));
  //   backward zero-init: selected rows exact + NON-selected EXACTLY zero.
  let c_bwd_zero = Att::first(Att::bad(Att::lane(dvz, 0::usize), 6, 14),
                   Att::first(Att::bad(Att::lane(dvz, 1::usize), 8, 14),
                   Att::first(Att::bad(Att::lane(dvz, 2::usize), 3, 14),
                   Att::first(Att::bad(Att::lane(dvz, 3::usize), 4, 14),
                   Att::first(Att::bad(Att::lane(dvz, 4::usize), 0, 14),
                              Att::bad(Att::lane(dvz, 5::usize), 0, 14))))));
  //   backward sentinel-init: selected = sentinel+grad, NON-selected BIT-UNCHANGED.
  let c_bwd_sent = Att::first(Att::bad(Att::lane(dvs, 0::usize), 906, 15),
                   Att::first(Att::bad(Att::lane(dvs, 1::usize), 909, 15),
                   Att::first(Att::bad(Att::lane(dvs, 2::usize), 913, 15),
                   Att::first(Att::bad(Att::lane(dvs, 3::usize), 915, 15),
                   Att::first(Att::bad(Att::lane(dvs, 4::usize), 920, 15),
                              Att::bad(Att::lane(dvs, 5::usize), 921, 15))))));

  // ── Emit attention.results (20 deterministic words). ──
  Att::put(results, 0::usize, Att::lane(s, 0::usize));  Att::put(results, 1::usize, Att::lane(s, 1::usize));
  Att::put(results, 2::usize, Att::lane(s, 2::usize));  Att::put(results, 3::usize, Att::lane(s, 3::usize));
  Att::put(results, 4::usize, Att::lane(s, 4::usize));  Att::put(results, 5::usize, Att::lane(s, 5::usize));
  Att::put(results, 6::usize, Att::lane(s, 6::usize));  Att::put(results, 7::usize, Att::lane(s, 7::usize));
  Att::put(results, 8::usize, Att::lane(s, 8::usize));
  Att::put(results, 9::usize, se0);  Att::put(results, 10::usize, se1);  Att::put(results, 11::usize, se2);
  Att::put(results, 12::usize, margin0); Att::put(results, 13::usize, margin1); Att::put(results, 14::usize, margin2);
  Att::put(results, 15::usize, o00); Att::put(results, 16::usize, o10);
  Att::put(results, 17::usize, lossf);
  Att::put(results, 18::usize, vt00); Att::put(results, 19::usize, vt20);
  let fd = Floor::openat(-100, "attention.results\0"::String, 577, 420);
  Floor::write_bytes(fd, results, 160);
  Floor::close(fd);

  Alloc::os_release(region);

  // ── The verdict fold — first failing check names itself (10..19), else 42. ──
  let v0 = c_scores;                                              // ATT-1 scores
  let v1 = Att::first(v0, c_sel);                                 // ATT-1 selection (incl. tie)
  let v2 = Att::first(v1, c_margin);                              // ATT-1 margins (δ + tie=0)
  let v3 = Att::first(v2, c_gather);                             // ATT-1 gather
  let v4 = Att::first(v3, c_bwd_zero);                           // ATT-2 pure gradient (non-sel = 0)
  let v5 = Att::first(v4, c_bwd_sent);                           // ATT-2 sentinel bit-unchanged
  let v6 = Att::first(v5, Att::bad(loss0, 8843, 16));            // ATT-3 initial loss
  let v7 = Att::first(v6, Att::bad_gt(loss0, loss1, 17));        // ATT-3 loss STRICTLY decreased
  let v8 = Att::first(v7, Att::bad(lossf, 0, 18));               // ATT-3 converged exactly (loss 0)
  let v9 = Att::first(v8, Att::first(Att::bad(vt00, 40, 18),
           Att::first(Att::bad(vt01, 50, 18),
           Att::first(Att::bad(vt10, 60, 18),
                      Att::bad(vt11, 70, 18)))));               // ATT-3 routed rows AT target
  let verdict = Att::first(v9, Att::first(Att::bad(vt20, 30, 19),
                               Att::bad(vt21, 31, 19)));        // ATT-3 un-routed row BIT-UNCHANGED
  match verdict == 0 {
    true  -> 42
    false -> verdict
  }
}
