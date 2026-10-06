// tensor_ttt_fed — VERIFIABLE FEDERATION over tic-tac-toe (capability C5,
// design_t4.md PART C5). THIS FILE is the full pipeline + the exit-42 proof chain.
// It REUSES the landed tensor_ttt kernels (frozen 48-unit conjunction layer + 9×48
// margin head, the retrograde sweep, the FNV/wsum fingerprints — COPIED into the
// `Fed` module, not cross-referenced) and PROVES: four contiguous index shards each
// train an honest head from Wh=0 (17 fixed passes); TWO Byzantine shards with
// DISTINCT roots (wrong-weights / steps-lie) are caught by REPLAY, not statistics;
// the verified pair merges by an exact power-of-two shift. NO recursion, NO `/`,
// NO `%`, NO float, NO new intrinsic, NO floor change. Prose in Fed.ckh.
//
// ─── THE SHARD SPLIT (design_t4.md §C5.1) ───────────────────────────────────────
//   boundaries [0,503,1005,1508,2010] → sizes 503/502/503/502. Each shard trains a
//   head from Wh=0 over the SHARED frozen features, 17 fixed passes, ascending.
//   true/replay hashes: 2163253686300414747, 14329133665344329375,
//   200948221688918917, 14479507780539750355.
//
// ─── THE TWO BYZANTINE ROOTS (§C5.2) ────────────────────────────────────────────
//   shard 2 WRONG-WEIGHTS: honest final, +1 class0 / −1 class1 in the first firing
//     column k*=0 (invariant-preserving, in-range). Submitted 2318272963322247071;
//     declared 17-epoch work replays to 200948221688918917 ≠ submission → FAIL.
//   shard 3 STEPS-LIE: declares 17 epochs, submits its genuine 1-epoch snapshot
//     14319591930173154397; replay of 17 epochs is 14479507780539750355 ≠ sub → FAIL.
//   BOTH preserve the per-column-sum-zero invariant AND lie in [−6,10]: the
//   statistical filter accepts all four (pass-sum 4); only replay refuses them
//   (verdict-sum 2). Verdicts [1,1,0,0].
//
// ─── THE MERGE (§C5.3) ──────────────────────────────────────────────────────────
//   verified count 2 (2^1) → (Wh0+Wh1)>>1 = 5158262737156228050, policy 1756/2010.
//   naive (Σ four)>>2 = 13006810372456514591, policy 1807/2010 (≠ verified). The `>>`
//   is the only division-like op, exact power of two. Σ Wh verified-merge = −77.
//
// ─── THE EXIT CHAIN (first-failure-wins; design_t4.md §C5.5) ─────────────────────
//   42 — TFD-1..5, DV all held.
//   10 — shard0 honest replay reproduces its final.   17 — verified count == 2.
//   11 — TFD-1: shard0 verdict PASS.                   18 — count a power of two.
//   12 — TFD-1: shard1 verdict PASS.                   19 — TFD-4: merge shift == 1.
//   13 — shard2 submission differs from its replay.    20 — TFD-4: naive ≠ verified.
//   14 — TFD-2: shard2 verdict FAIL (wrong weights).   21 — TFD-3: both Byzantine in range.
//   15 — shard3 submission differs from its replay.    22 — TFD-3: invariant pass-sum == 4.
//   16 — TFD-2: shard3 verdict FAIL (steps lie).       23 — TFD-3: replay verdict-sum == 2.
//                                                      24 — TFD-5: replay steps == 34170.
//
// ─── THE RESULTS FILE (ttt_fed.results, 35 words = 280 bytes) ────────────────────
//   [0] n=2010 [1] K=4 [2..5] sizes 503/502/503/502 [6..9] true/replay hash
//   [10..13] submitted hash [14..17] verdicts 1/1/0/0 [18] vcount=2 [19] shift=1
//   [20] verified merge [21] naive merge [22] merges differ=1 [23] vmerge policy=1756
//   [24] nmerge policy=1807 [25] invariant pass-sum=4 [26] replay verdict-sum=2
//   [27] byz2 root=0 [28] byz2 in-range=1 [29] byz3 root=1 [30] byz3 in-range=1
//   [31] range min=−6 [32] range max=10 [33] replay steps=34170 [34] Σ Wh vmerge=−77

mod Main

fn main() -> Int {
  let region = Alloc::os_acquire(1600000::usize);
  // ── Constant tables + per-code decode scratch. ──
  let pow3  = Alloc::slice(region, 0::usize, 72::usize);
  let lines = Alloc::slice(region, 72::usize, 192::usize);
  let units = Alloc::slice(region, 264::usize, 1536::usize);
  let cells = Alloc::slice(region, 1800::usize, 72::usize);
  // ── Per-code retrograde tables (19683 Int lanes each). ──
  let outc  = Alloc::slice(region, 2088::usize, 157464::usize);
  let dist  = Alloc::slice(region, 159552::usize, 157464::usize);
  let best  = Alloc::slice(region, 317016::usize, 157464::usize);
  // ── The 2010-record example table (stride 59). ──
  let ex    = Alloc::slice(region, 474480::usize, 949192::usize);
  // ── Head scratch + the four shard finals + the two submissions + replay + merges. ──
  let z       = Alloc::slice(region, 1423672::usize, 72::usize);
  let dz      = Alloc::slice(region, 1423744::usize, 72::usize);
  let final0  = Alloc::slice(region, 1423816::usize, 3456::usize);
  let final1  = Alloc::slice(region, 1427272::usize, 3456::usize);
  let final2  = Alloc::slice(region, 1430728::usize, 3456::usize);
  let final3  = Alloc::slice(region, 1434184::usize, 3456::usize);
  let sub2    = Alloc::slice(region, 1437640::usize, 3456::usize);   // shard2 wrong-weights
  let sub3    = Alloc::slice(region, 1441096::usize, 3456::usize);   // shard3 1-epoch snapshot
  let rep     = Alloc::slice(region, 1444552::usize, 3456::usize);   // replay scratch
  let vs      = Alloc::slice(region, 1448008::usize, 3456::usize);   // verified-subset sum
  let ns      = Alloc::slice(region, 1451464::usize, 3456::usize);   // naive Σ-four sum
  let vmerge  = Alloc::slice(region, 1454920::usize, 3456::usize);   // verified merge
  let nmerge  = Alloc::slice(region, 1458376::usize, 3456::usize);   // naive merge
  let results = Alloc::slice(region, 1461832::usize, 280::usize);    // ttt_fed.results (35)

  Fed::fill_pow3(pow3);
  Fed::fill_lines(lines);
  Fed::fill_units(lines, units);
  Fed::sweep(pow3, lines, cells, outc, dist, best);
  let nex = Fed::build_examples(pow3, lines, units, cells, best, ex);

  // ═══ HONEST TRAINING: 4 shards, 17 fixed passes from Wh=0. shard3 captures its ═══
  //     1-epoch snapshot into sub3 (the steps-lie submission). Boundaries fixed.
  let ap0 = Fed::train_range(ex, 0, 503, 17, 0 - 1, final0, sub3, z, dz);
  let ap1 = Fed::train_range(ex, 503, 1005, 17, 0 - 1, final1, sub3, z, dz);
  let ap2 = Fed::train_range(ex, 1005, 1508, 17, 0 - 1, final2, sub3, z, dz);
  let ap3 = Fed::train_range(ex, 1508, 2010, 17, 1, final3, sub3, z, dz);
  // The shard SIZES (contiguous range widths from the fixed boundaries).
  let sz0 = 503 - 0;
  let sz1 = 1005 - 503;
  let sz2 = 1508 - 1005;
  let sz3 = 2010 - 1508;
  let fh0 = Fed::whash(final0);
  let fh1 = Fed::whash(final1);
  let fh2 = Fed::whash(final2);
  let fh3 = Fed::whash(final3);

  // ═══ SUBMISSIONS: 0,1 honest; 2 = wrong-weights of final2; 3 = its 1-epoch snap. ═══
  let byz2_root = 0;                              // 0 = wrong-weights
  let kstar = Fed::make_wrong_weights(final2, sub2);
  let byz3_root = 1;                              // 1 = steps-lie
  let sh0 = Fed::whash(final0);                   // sub0 == final0
  let sh1 = Fed::whash(final1);                   // sub1 == final1
  let sh2 = Fed::whash(sub2);
  let sh3 = Fed::whash(sub3);

  // ═══ COORDINATOR REPLAY: re-run each declared (range, 17, lr) from Wh=0; bit-compare ═══
  //     the submission to the replay. Replay reproduces the DECLARATION, not the lie.
  Fed::zero_head(rep);
  let rs0 = Fed::train_range(ex, 0, 503, 17, 0 - 1, rep, sub3, z, dz);
  let rh0 = Fed::whash(rep);
  let v0 = Fed::verdict_of(final0, rep);
  Fed::zero_head(rep);
  let rs1 = Fed::train_range(ex, 503, 1005, 17, 0 - 1, rep, sub3, z, dz);
  let rh1 = Fed::whash(rep);
  let v1 = Fed::verdict_of(final1, rep);
  Fed::zero_head(rep);
  let rs2 = Fed::train_range(ex, 1005, 1508, 17, 0 - 1, rep, sub3, z, dz);
  let rh2 = Fed::whash(rep);
  let sub2_ne = Fed::regions_differ(sub2, rep, 432);   // 1 iff sub2 differs from replay
  let v2 = Fed::verdict_of(sub2, rep);
  Fed::zero_head(rep);
  let rs3 = Fed::train_range(ex, 1508, 2010, 17, 0 - 1, rep, sub3, z, dz);
  let rh3 = Fed::whash(rep);
  let sub3_ne = Fed::regions_differ(sub3, rep, 432);   // 1 iff sub3 differs from replay
  let v3 = Fed::verdict_of(sub3, rep);

  let vcount = ((v0 + v1) + v2) + v3;
  let replay_verdict_sum = vcount;
  let shift = Fed::ilog2(vcount);
  let pow2check = Floor::band::<Int>(vcount, vcount - 1);

  // ═══ VERIFIED MERGE (Wh0+Wh1)>>shift; NAIVE MERGE (Σ four)>>log2(4). ═══
  Fed::zero_head(vs);
  Fed::add_masked(vs, final0, v0);
  Fed::add_masked(vs, final1, v1);
  Fed::add_masked(vs, sub2, v2);
  Fed::add_masked(vs, sub3, v3);
  Fed::shr_into(vs, vmerge, shift);
  let vmerge_hash = Fed::whash(vmerge);

  Fed::zero_head(ns);
  Fed::add_masked(ns, final0, 1);
  Fed::add_masked(ns, final1, 1);
  Fed::add_masked(ns, sub2, 1);
  Fed::add_masked(ns, sub3, 1);
  let naive_shift = Fed::ilog2(4);
  Fed::shr_into(ns, nmerge, naive_shift);
  let nmerge_hash = Fed::whash(nmerge);

  let merges_differ = match Fed::regions_differ(vmerge, nmerge, 432) == 1 { true -> 1     false -> 0 };
  let vmerge_policy = Fed::policy_correct(ex, nex, vmerge, z);
  let nmerge_policy = Fed::policy_correct(ex, nex, nmerge, z);

  // ═══ THE STATISTICAL FILTER vs THE REPLAY (the FED-6 punchline) ═══
  let inv_pass_sum = ((Fed::colsum_zero(final0) + Fed::colsum_zero(final1))
                    + Fed::colsum_zero(sub2)) + Fed::colsum_zero(sub3);

  // Honest element range over the 4 honest finals; both Byzantine submissions in it.
  let mn0 = Fed::wmin(final0);   let mn1 = Fed::wmin(final1);
  let mn2 = Fed::wmin(final2);   let mn3 = Fed::wmin(final3);
  let gmin01 = match mn0 < mn1 { true -> mn0     false -> mn1 };
  let gmin23 = match mn2 < mn3 { true -> mn2     false -> mn3 };
  let gmin = match gmin01 < gmin23 { true -> gmin01     false -> gmin23 };
  let mx0 = Fed::wmax(final0);   let mx1 = Fed::wmax(final1);
  let mx2 = Fed::wmax(final2);   let mx3 = Fed::wmax(final3);
  let gmax01 = match mx0 > mx1 { true -> mx0     false -> mx1 };
  let gmax23 = match mx2 > mx3 { true -> mx2     false -> mx3 };
  let gmax = match gmax01 > gmax23 { true -> gmax01     false -> gmax23 };
  let byz2_inrange = Fed::in_range(sub2, gmin, gmax);
  let byz3_inrange = Fed::in_range(sub3, gmin, gmax);

  let replay_steps = 17 * nex;
  let wsum_vmerge = Fed::wsum(vmerge);

  // ── Emit ttt_fed.results (35 deterministic words). ──
  Fed::iput(results, 0, nex);
  Fed::iput(results, 1, 4);
  Fed::iput(results, 2, sz0);
  Fed::iput(results, 3, sz1);
  Fed::iput(results, 4, sz2);
  Fed::iput(results, 5, sz3);
  Fed::iput(results, 6, fh0);
  Fed::iput(results, 7, fh1);
  Fed::iput(results, 8, fh2);
  Fed::iput(results, 9, fh3);
  Fed::iput(results, 10, sh0);
  Fed::iput(results, 11, sh1);
  Fed::iput(results, 12, sh2);
  Fed::iput(results, 13, sh3);
  Fed::iput(results, 14, v0);
  Fed::iput(results, 15, v1);
  Fed::iput(results, 16, v2);
  Fed::iput(results, 17, v3);
  Fed::iput(results, 18, vcount);
  Fed::iput(results, 19, shift);
  Fed::iput(results, 20, vmerge_hash);
  Fed::iput(results, 21, nmerge_hash);
  Fed::iput(results, 22, merges_differ);
  Fed::iput(results, 23, vmerge_policy);
  Fed::iput(results, 24, nmerge_policy);
  Fed::iput(results, 25, inv_pass_sum);
  Fed::iput(results, 26, replay_verdict_sum);
  Fed::iput(results, 27, byz2_root);
  Fed::iput(results, 28, byz2_inrange);
  Fed::iput(results, 29, byz3_root);
  Fed::iput(results, 30, byz3_inrange);
  Fed::iput(results, 31, gmin);
  Fed::iput(results, 32, gmax);
  Fed::iput(results, 33, replay_steps);
  Fed::iput(results, 34, wsum_vmerge);
  let fd = Floor::openat(-100, "ttt_fed.results\0"::String, 577, 420);
  Floor::write_bytes(fd, results, 280);
  Floor::close(fd);

  Alloc::os_release(region);

  // ── The verdict fold — first failing check names itself (10..24), else 42. ──
  let c10 = Fed::bad(fh0, rh0, 10);                    // shard0 honest replay reproduces final
  let c11 = Fed::bad(v0, 1, 11);                       // TFD-1 shard0 verdict PASS
  let c12 = Fed::bad(v1, 1, 12);                       // TFD-1 shard1 verdict PASS
  let c13 = Fed::bad(sub2_ne, 1, 13);                  // shard2 submission differs from replay
  let c14 = Fed::bad(v2, 0, 14);                       // TFD-2 shard2 verdict FAIL
  let c15 = Fed::bad(sub3_ne, 1, 15);                  // shard3 submission differs from replay
  let c16 = Fed::bad(v3, 0, 16);                       // TFD-2 shard3 verdict FAIL
  let c17 = Fed::bad(vcount, 2, 17);                   // verified count == 2
  let c18 = Fed::bad(pow2check, 0, 18);                // count a power of two
  let c19 = Fed::bad(shift, 1, 19);                    // TFD-4 merge shift == 1
  let c20 = Fed::bad(merges_differ, 1, 20);            // TFD-4 naive ≠ verified
  let c21 = Fed::bad(byz2_inrange * byz3_inrange, 1, 21);  // TFD-3 both Byzantine in range
  let c22 = Fed::bad(inv_pass_sum, 4, 22);             // TFD-3 invariant pass-sum == 4
  let c23 = Fed::bad(replay_verdict_sum, 2, 23);       // TFD-3 replay verdict-sum == 2
  let c24 = Fed::bad(replay_steps, 34170, 24);         // TFD-5 replay steps == 34170

  let a0 = c10;
  let a1 = Fed::first(a0, c11);
  let a2 = Fed::first(a1, c12);
  let a3 = Fed::first(a2, c13);
  let a4 = Fed::first(a3, c14);
  let a5 = Fed::first(a4, c15);
  let a6 = Fed::first(a5, c16);
  let a7 = Fed::first(a6, c17);
  let a8 = Fed::first(a7, c18);
  let a9 = Fed::first(a8, c19);
  let a10 = Fed::first(a9, c20);
  let a11 = Fed::first(a10, c21);
  let a12 = Fed::first(a11, c22);
  let a13 = Fed::first(a12, c23);
  let verdict = Fed::first(a13, c24);
  match verdict == 0 {
    true  -> 42
    false -> verdict
  }
}
