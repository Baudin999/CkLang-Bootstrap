// tensor_backprop — the "backward IS forward" stone: general strided matrix
// multiply (`Tensor::matmul`) and its BACKWARD pass expressed as THE SAME KERNEL
// over TRANSPOSED VIEWS — the free-transpose payoff. `dA = dC·Bᵀ` and
// `dB = Aᵀ·dC` are not new kernels; they are `matmul` calls with one operand's
// stride pair SWAPPED. Zero data movement, zero new codegen — pure stride
// algebra. All CkLang over `Tensor.ck` + `Alloc`, fixed-point `Int` lanes, one
// up-front fenced region, no float, no `/` (integer-native by design — the
// learning rate is a RIGHT SHIFT).
//
// ─── THE FORWARD, BY HAND (MM-1) ──────────────────────────────────────────────
// A (2×3) · B (3×2) = C (2×2), small distinct values:
//
//   A = | 1 2 3 |     B = |  7  8 |
//       | 4 5 6 |         |  9 10 |
//                         | 11 12 |
//
//   C[0,0] = 1·7 + 2·9  + 3·11 = 58     C[0,1] = 1·8 + 2·10 + 3·12 = 64
//   C[1,0] = 4·7 + 5·9  + 6·11 = 139    C[1,1] = 4·8 + 5·10 + 6·12 = 154
//
//   C = |  58  64 |
//       | 139 154 |
//
// ─── THE BACKWARD, BY HAND — THE SAME KERNEL, STRIDES SWAPPED (MM-2) ───────────
// Given the upstream gradient dC (small distinct values), the reverse-mode
// gradients of `C = A·B` are, EXACTLY:
//
//   dC = | 1 2 |     dA[2×3] = dC · Bᵀ        dB[3×2] = Aᵀ · dC
//        | 3 4 |
//
// Bᵀ (2×3, B's region with its stride pair swapped — a VIEW, no copy):
//   Bᵀ = | 7  9 11 |     dA[0,·] = |1 2|·Bᵀ = | 1·7+2·8  1·9+2·10  1·11+2·12 |
//        | 8 10 12 |                          = |   23       29        35     |
//                        dA[1,·] = |3 4|·Bᵀ = | 3·7+4·8  3·9+4·10  3·11+4·12 |
//                                            = |   53       67        81     |
//   dA = | 23 29 35 |
//        | 53 67 81 |
//
// Aᵀ (3×2, A's region with its stride pair swapped — a VIEW):
//   Aᵀ = | 1 4 |     dB[·,0] over Aᵀ·dC columns, dB[·,1] likewise:
//        | 2 5 |       dB[0,0]=1·1+4·3=13  dB[0,1]=1·2+4·4=18
//        | 3 6 |       dB[1,0]=2·1+5·3=17  dB[1,1]=2·2+5·4=24
//                      dB[2,0]=3·1+6·3=21  dB[2,1]=3·2+6·4=30
//   dB = | 13 18 |
//        | 17 24 |
//        | 21 30 |
//
// THE FORWARD-TRANSPOSE IDENTITY (the same kernel, ALL strides swapped): running
// `matmul(Bᵀ, Aᵀ)` yields `Cᵀ = Bᵀ·Aᵀ = (A·B)ᵀ` — the transpose of C, for free:
//   Cᵀ = | 58 139 |   →  Cᵀ[0,1] = 139 = C[1,0], Cᵀ[1,0] = 64 = C[0,1].
//        | 64 154 |
//
// ─── THE DESCENT, BY HAND — THE MATMUL SUBSTRATE LEARNS (MM-3) ─────────────────
// One gradient-descent step on A against a target `C*`, proving the loss STRICTLY
// decreases. Objective `L = Σ (C − C*)²` over the flattened 2×2 output (4 lanes).
// Target `C* = C − 40` in every entry (a residual the step must shrink):
//
//   C* = | 18  24 |     residual R = C − C* = | 40 40 |   L0 = 40²·4 = 6400
//        | 99 114 |                           | 40 40 |
//
//   upstream dC = 2·R = | 80 80 |    (backward_loss: dloss(err) = 2·err)
//                       | 80 80 |
//   dA = dC · Bᵀ  (backward_a, B's strides swapped):
//        dA[i,·] = |80 80|·Bᵀ = | 80·7+80·8  80·9+80·10  80·11+80·12 |
//                             = |   1200        1520        1840     |  (both rows equal)
//   update  A := A − (dA >> 10)   (lr = 1/1024, a RIGHT SHIFT — no divide):
//        1200>>10 = 1, 1520>>10 = 1, 1840>>10 = 1  →  every A lane drops by 1:
//        A' = | 0 1 2 |
//             | 3 4 5 |
//   re-forward  C' = A'·B:
//        C'[0,·] = |0 1 2|·B = | 0·7+1·9+2·11  0·8+1·10+2·12 | = | 31  34 |
//        C'[1,·] = |3 4 5|·B = | 3·7+4·9+5·11  3·8+4·10+5·12 | = | 112 124 |
//        R' = C' − C* = | 13 10 |   L1 = 13²+10²+13²+10² = 169+100+169+100 = 538
//                       | 13 10 |
//   L0 = 6400  >  L1 = 538  — the matmul substrate learned (strict decrease).
//
// ─── THE RUN (`fn main`, the exit-42 proof chain) ─────────────────────────────
//   1. carves ONE 65536-byte region into A, B, C, dC, dA, dB, Cᵀ, and the
//      independent descent block (A-copy, pred, target, dC-grad, dA-grad);
//   2. forward `matmul` → C, checked against the hand table (MM-1);
//   3. backward `backward_a`/`backward_b` (each ONE matmul, strides swapped) →
//      dA, dB, checked lane-for-lane against the hand table (MM-2);
//   4. the forward-transpose identity `matmul(Bᵀ, Aᵀ) = Cᵀ` (MM-2 bridge);
//   5. one descent step on the A-copy, asserting L0 = 6400, L1 = 538, L1 < L0
//      (MM-3 — the matmul substrate decreases loss);
//   6. emits backprop.results (the stable byte layout below).
//   Exit 42 iff every hand value matches; a distinct code (10..19) names the
//   FIRST failing check (`Back::first`/`bad`, the proof-chain fold).
//
// ─── THE RESULTS FILE ─────────────────────────────────────────────────────────
// Raw little-endian `Int` words to "backprop.results" via the per-emit fd
// discipline (`openat` O_WRONLY|O_CREAT|O_TRUNC = 577, mode 420 → `write_bytes`
// → `close`, the Meta.ck shape). ONE write ships 12 words (96 bytes); the layout
// is STABLE and EVERY word deterministic (no timing / no statm) — so the runner
// byte-compares the WHOLE file across separate invocations (DV-2-for-backprop):
//
//   offset  word  field
//   ─────────────────────────────────────────────────────────────────────────
//   [0]      0    forward C[0,0]              (= 58)
//   [8]      1    forward C[0,1]              (= 64)
//   [16]     2    forward C[1,0]              (= 139)
//   [24]     3    forward C[1,1]              (= 154)
//   [32]     4    dA[0,0]  (backward-A, first lane, dC·Bᵀ)   (= 23)
//   [40]     5    dA[1,2]  (backward-A, last  lane)          (= 81)
//   [48]     6    dB[0,0]  (backward-B, first lane, Aᵀ·dC)   (= 13)
//   [56]     7    dB[2,1]  (backward-B, last  lane)          (= 30)
//   [64]     8    descent loss0                              (= 6400)
//   [72]     9    descent loss1 (post one step)              (= 538)
//   [80]    10    lr_shift (the right-shift learning rate)   (= 10)
//   [88]    11    loss drop  (loss0 − loss1)                 (= 5862)
//
// THE NATIVE TESTS live in Probes.ck — and this slice, for the FIRST time, they
// include the MEMORY matmul kernels asserted through CkLang's own `test fn`
// surface (the per-module memory wall fell far enough — Back.ckh's prose). The
// pure view-algebra half (the offset law generalized to the matmul geometry) is
// there too.

mod Main

fn main() -> Int {
  let region = Alloc::os_acquire(65536::usize);
  // ── Forward / backward tensors (A and B untouched by the checks). ──
  let a  = Alloc::slice(region, 0::usize, 48::usize);    // A  2×3, row-major (rs=24, cs=8)
  let b  = Alloc::slice(region, 48::usize, 48::usize);   // B  3×2, row-major (rs=16, cs=8)
  let c  = Alloc::slice(region, 96::usize, 32::usize);   // C  2×2
  let dc = Alloc::slice(region, 128::usize, 32::usize);  // dC 2×2 (distinct values)
  let da = Alloc::slice(region, 160::usize, 48::usize);  // dA 2×3 (dense)
  let db = Alloc::slice(region, 208::usize, 48::usize);  // dB 3×2 (dense)
  let ct = Alloc::slice(region, 256::usize, 32::usize);  // Cᵀ 2×2
  // ── The independent descent block (does not disturb the checks above). ──
  let ad  = Alloc::slice(region, 304::usize, 48::usize); // A-copy 2×3
  let cp  = Alloc::slice(region, 352::usize, 32::usize); // pred   2×2
  let tg  = Alloc::slice(region, 400::usize, 32::usize); // target 2×2
  let dcg = Alloc::slice(region, 432::usize, 32::usize); // dC-grad 2×2
  let dad = Alloc::slice(region, 464::usize, 48::usize); // dA-grad 2×3
  // ── The results slice. ──
  let results = Alloc::slice(region, 512::usize, 96::usize);

  // A = [[1,2,3],[4,5,6]] ; B = [[7,8],[9,10],[11,12]] ; dC = [[1,2],[3,4]].
  Back::put(a, 0::usize, 1); Back::put(a, 1::usize, 2); Back::put(a, 2::usize, 3);
  Back::put(a, 3::usize, 4); Back::put(a, 4::usize, 5); Back::put(a, 5::usize, 6);
  Back::put(b, 0::usize, 7); Back::put(b, 1::usize, 8); Back::put(b, 2::usize, 9);
  Back::put(b, 3::usize, 10); Back::put(b, 4::usize, 11); Back::put(b, 5::usize, 12);
  Back::put(dc, 0::usize, 1); Back::put(dc, 1::usize, 2); Back::put(dc, 2::usize, 3); Back::put(dc, 3::usize, 4);

  // (2) FORWARD: C := A·B, all natural strides.
  Tensor::matmul(a, b, c, 2::usize, 3::usize, 2::usize, 24::usize, 8::usize, 16::usize, 8::usize, 16::usize, 8::usize);

  // (3) BACKWARD — the SAME kernel, strides swapped (the free transpose):
  //   dA = dC·Bᵀ (backward_a swaps B's pair) ; dB = Aᵀ·dC (backward_b swaps A's pair).
  Tensor::backward_a(dc, b, da, 2::usize, 3::usize, 2::usize, 16::usize, 8::usize, 16::usize, 8::usize, 24::usize, 8::usize);
  Tensor::backward_b(a, dc, db, 2::usize, 3::usize, 2::usize, 24::usize, 8::usize, 16::usize, 8::usize, 16::usize, 8::usize);

  // (4) FORWARD-TRANSPOSE IDENTITY: matmul(Bᵀ, Aᵀ) = Cᵀ = (A·B)ᵀ — BOTH strides
  //     swapped, same untouched regions. Cᵀ[0,·]=[58,139], Cᵀ[1,·]=[64,154].
  Tensor::matmul(b, a, ct, 2::usize, 3::usize, 2::usize, 8::usize, 16::usize, 8::usize, 24::usize, 16::usize, 8::usize);

  // (5) DESCENT: one SGD step on the A-copy against C* = C − 40 (each entry).
  Back::put(ad, 0::usize, 1); Back::put(ad, 1::usize, 2); Back::put(ad, 2::usize, 3);
  Back::put(ad, 3::usize, 4); Back::put(ad, 4::usize, 5); Back::put(ad, 5::usize, 6);
  Back::put(tg, 0::usize, 18); Back::put(tg, 1::usize, 24); Back::put(tg, 2::usize, 99); Back::put(tg, 3::usize, 114);
  Tensor::matmul(ad, b, cp, 2::usize, 3::usize, 2::usize, 24::usize, 8::usize, 16::usize, 8::usize, 16::usize, 8::usize);
  let loss0 = Tensor::sse(cp, tg, 4::usize);                       // 6400
  Tensor::backward_loss(cp, tg, dcg, 4::usize);                    // dC = 2·(pred − target)
  Tensor::backward_a(dcg, b, dad, 2::usize, 3::usize, 2::usize, 16::usize, 8::usize, 16::usize, 8::usize, 24::usize, 8::usize);
  Tensor::sgd_update(ad, dad, 6::usize, 10);                       // A -= dA >> 10
  Tensor::matmul(ad, b, cp, 2::usize, 3::usize, 2::usize, 24::usize, 8::usize, 16::usize, 8::usize, 16::usize, 8::usize);
  let loss1 = Tensor::sse(cp, tg, 4::usize);                       // 538

  // ── Read the forward C lanes into locals BEFORE release (no use-after-free:
  //    the region is freed below; the fold reads only locals — the `Fed` law). ──
  let c0 = Back::lane(c, 0::usize);
  let c1 = Back::lane(c, 1::usize);
  let c2 = Back::lane(c, 2::usize);
  let c3 = Back::lane(c, 3::usize);

  // ── The dA / dB lane checks, each folding its lanes to one code. ──
  let c_da = Back::first(Back::bad(Back::lane(da, 0::usize), 23, 14),
             Back::first(Back::bad(Back::lane(da, 1::usize), 29, 14),
             Back::first(Back::bad(Back::lane(da, 2::usize), 35, 14),
             Back::first(Back::bad(Back::lane(da, 3::usize), 53, 14),
             Back::first(Back::bad(Back::lane(da, 4::usize), 67, 14),
                         Back::bad(Back::lane(da, 5::usize), 81, 14))))));
  let c_db = Back::first(Back::bad(Back::lane(db, 0::usize), 13, 15),
             Back::first(Back::bad(Back::lane(db, 1::usize), 18, 15),
             Back::first(Back::bad(Back::lane(db, 2::usize), 17, 15),
             Back::first(Back::bad(Back::lane(db, 3::usize), 24, 15),
             Back::first(Back::bad(Back::lane(db, 4::usize), 21, 15),
                         Back::bad(Back::lane(db, 5::usize), 30, 15))))));
  let c_ct = Back::first(Back::bad(Back::lane(ct, 0::usize), 58, 16),
             Back::first(Back::bad(Back::lane(ct, 1::usize), 139, 16),
             Back::first(Back::bad(Back::lane(ct, 2::usize), 64, 16),
                         Back::bad(Back::lane(ct, 3::usize), 154, 16))));

  // ── Emit backprop.results (per-emit fd discipline; every word deterministic). ──
  Back::put(results, 0::usize, c0);
  Back::put(results, 1::usize, c1);
  Back::put(results, 2::usize, c2);
  Back::put(results, 3::usize, c3);
  Back::put(results, 4::usize, Back::lane(da, 0::usize));
  Back::put(results, 5::usize, Back::lane(da, 5::usize));
  Back::put(results, 6::usize, Back::lane(db, 0::usize));
  Back::put(results, 7::usize, Back::lane(db, 5::usize));
  Back::put(results, 8::usize, loss0);
  Back::put(results, 9::usize, loss1);
  Back::put(results, 10::usize, 10);
  Back::put(results, 11::usize, loss0 - loss1);
  let fd = Floor::openat(-100, "backprop.results\0"::String, 577, 420);
  Floor::write_bytes(fd, results, 96);
  Floor::close(fd);

  Alloc::os_release(region);

  // ── The verdict fold — first failing check names itself (10..19), else 42. ──
  let v0 = Back::bad(c0, 58, 10);              // forward C[0,0]
  let v1 = Back::first(v0, Back::bad(c1, 64, 11));   // forward C[0,1]
  let v2 = Back::first(v1, Back::bad(c2, 139, 12));  // forward C[1,0]
  let v3 = Back::first(v2, Back::bad(c3, 154, 13));  // forward C[1,1]
  let v4 = Back::first(v3, c_da);                                   // MM-2: dA = dC·Bᵀ (transposed view)
  let v5 = Back::first(v4, c_db);                                   // MM-2: dB = Aᵀ·dC (transposed view)
  let v6 = Back::first(v5, c_ct);                                   // MM-2: Cᵀ = Bᵀ·Aᵀ (all strides swapped)
  let v7 = Back::first(v6, Back::bad(loss0, 6400, 17));             // MM-3: initial loss
  let v8 = Back::first(v7, Back::bad(loss1, 538, 18));              // MM-3: post-step loss
  let v  = Back::first(v8, Back::bad_gt(loss0, loss1, 19));         // MM-3: loss STRICTLY decreased
  match v == 0 {
    true  -> 42
    false -> v
  }
}
