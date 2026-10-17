// tensor_ttt — the tic-tac-toe perfect-play stone (phase-2 of the ml-challenges
// track). THIS FILE is the FULL pipeline: the DATA-GENERATION half (perfect-play
// LABELS, TTT-1; the tactical DATASET, TTT-2) AND the TRAINING half (a FROZEN
// 48-unit ReLU conjunction layer feeding a TRAINED 9×48 multi-class margin head,
// TTT-3..7). Loss `4792 → … → 0` in the closed E = 17 epochs; policy 2010/2010;
// deterministic across two in-process runs. Everything is pure CkLang over the tiny
// floor — a board is a base-3 integer in [0, 19683); the sweep is a SINGLE descending
// `while<19683>` retrograde DP; the head is integer margin descent. NO rescale (scale
// S = 1, lr_shift = 0 — design.md §5/§6), NO `/`, NO `%`, NO float, NO new intrinsic,
// NO floor change. Encoding/sweep/dataset/training prose in Ttt.ckh; the native
// `test fn` surface in Probes.ck.
//
// ─── THE HAND TABLE (tables.md §A — the label anchors the sweep must reproduce) ──
//   name            board          code   label  outcome
//   forced_win      XOO|X..|...      52     6      +1   (complete the column at 6)
//   win_over_block  OO.|XX.|...     116     5      +1   (take the win, ignore the block)
//   block_to_draw   OXX|.O.|...     176     8       0   (block the diagonal, draw)
//   block_but_lost  OXX|O..|...      68     6      −1   (block slowest, already lost)
//   draw_endgame    OOX|XXO|OX.    4256     8       0   (forced last move; NOT tactical)
//   outcome(empty board 0) = 0; label domain = 2423; dataset = 2010 = 1498 + 512.
//
// ─── THE FROZEN LAYER + MARGIN HEAD (tables.md §B/§C — the training anchors) ─────
//   FROZEN A: 48 units unit(t,u,v,p) = relu([u==p]+[v==p]+[t==0]−2); k=22/23/46 fire
//   the first three hand steps. HEAD Wh (9×48, init 0), z = Wh·h, margin δ=1, online.
//   Step 0 (code 52, y=6, unit 22): dz = [·,·,·,·,+1,+1,−4,+1,+1] over legal {4,5,6,7,8}
//   ⇒ column 22 = [+4 at cell 6, −1 at 4,5,7,8]. Loss curve (18 words):
//   4792,272,136,200,99,89,66,34,42,10,15,10,8,1,1,13,25,0 → converges epoch 17.
//   whash(final) = 12898097497737624469 (FNV-1a of the 432 head weights).
//
// ─── THE EXIT CHAIN (first-failure-wins fold; design.md §8) ──────────────────────
//   42 — TTT-1..7 all held.
//   10 — TTT-1: empty-board outcome ≠ 0 (draw).       15 — TTT-4: not converged (lossf ≠ 0).
//   11 — TTT-1: a named label/outcome ≠ §A, or ldom.  16 — TTT-4: epochs ≠ 17.
//   12 — TTT-2: dataset size ≠ 2010.                  17 — TTT-4: loss curve word off.
//   13 — TTT-2: win/block split ≠ 1498/512.           18 — TTT-5: policy ≠ 2010.
//   14 — TTT-3: initial loss ≠ 4792.                  19 — TTT-6: a ckpt weight-sum ≠ 0.
//                                                     20 — TTT-7: two runs diverged.
//
// ─── THE RESULTS FILE (ttt.results, 28 deterministic words = 224 bytes) ──────────
//   [0] n=2010 [1] epochs=17 [2] steps=34170 [3] policy=2010 [4] loss0=4792
//   [5] loss1=272 [6] lossf=0 [7] ncurve=18 [8..25] loss curve [26] wsum=0 [27] whash

mod Main

fn main() -> Int {
  let region = Alloc::os_acquire(1600000::usize);
  // ── Constant tables + per-code decode scratch. ──
  let pow3    = Alloc::slice(region, 0::usize, 72::usize);        // 3^0 .. 3^8
  let lines   = Alloc::slice(region, 72::usize, 192::usize);      // 8 lines × 3
  let units   = Alloc::slice(region, 264::usize, 1536::usize);    // 48 frozen units × 4
  let cells   = Alloc::slice(region, 1800::usize, 72::usize);     // decode scratch (9)
  // ── Per-code retrograde tables (19683 Int lanes each). ──
  let outc    = Alloc::slice(region, 1872::usize, 157464::usize);
  let dist    = Alloc::slice(region, 159336::usize, 157464::usize);
  let best    = Alloc::slice(region, 316800::usize, 157464::usize);
  // ── The example table (2010 records, stride 59; +1 scratch slot = 2011·59·8). ──
  let ex      = Alloc::slice(region, 474264::usize, 949192::usize);
  // ── Head-training scratch + weights + per-epoch checkpoints (two runs). ──
  let z       = Alloc::slice(region, 1423456::usize, 72::usize);   // scores (9)
  let dz      = Alloc::slice(region, 1423528::usize, 72::usize);   // subgradient (9)
  let wh      = Alloc::slice(region, 1423600::usize, 3456::usize); // head 9×48 (run 1)
  let wh2     = Alloc::slice(region, 1427056::usize, 3456::usize); // head 9×48 (run 2)
  let losses  = Alloc::slice(region, 1430512::usize, 256::usize);  // loss curve (run 1)
  let sums    = Alloc::slice(region, 1430768::usize, 256::usize);  // ckpt weight-sums
  let hashes  = Alloc::slice(region, 1431024::usize, 256::usize);  // ckpt weight-hashes
  let losses2 = Alloc::slice(region, 1431280::usize, 256::usize);  // loss curve (run 2)
  let sums2   = Alloc::slice(region, 1431536::usize, 256::usize);
  let hashes2 = Alloc::slice(region, 1431792::usize, 256::usize);
  let census  = Alloc::slice(region, 1432048::usize, 128::usize);  // dataset census
  let results = Alloc::slice(region, 1432176::usize, 224::usize);  // ttt.results (28)

  Ttt::fill_pow3(pow3);
  Ttt::fill_lines(lines);
  Ttt::fill_units(lines, units);
  Ttt::sweep(pow3, lines, cells, outc, dist, best);
  Ttt::count_dataset(pow3, lines, cells, census);
  let nex = Ttt::build_examples(pow3, lines, units, cells, best, ex);

  // ── Run 1: train the head to convergence over the 2010 examples. ──
  let conv1 = Ttt::train(ex, nex, wh, losses, sums, hashes, z, dz);
  let policy1 = Ttt::policy_correct(ex, nex, wh, z);
  let wsum_f  = Ttt::wsum(wh);
  let whash_f = Ttt::whash(wh);
  // ── Run 2: a fresh zeroed head (wh2), identical inputs — the determinism witness. ──
  let conv2 = Ttt::train(ex, nex, wh2, losses2, sums2, hashes2, z, dz);
  let policy2 = Ttt::policy_correct(ex, nex, wh2, z);
  let wh_diff    = Ttt::regions_differ(wh, wh2, 432);
  let curve_diff = Ttt::regions_differ(losses, losses2, 18);

  // ── Emit ttt.results (28 deterministic words) from run 1. ──
  Ttt::iput(results, 0, nex);
  Ttt::iput(results, 1, conv1);
  Ttt::iput(results, 2, conv1 * nex);
  Ttt::iput(results, 3, policy1);
  Ttt::iput(results, 4, Ttt::iget(losses, 0));
  Ttt::iput(results, 5, Ttt::iget(losses, 1));
  Ttt::iput(results, 6, Ttt::iget(losses, conv1));
  Ttt::iput(results, 7, conv1 + 1);
  let mut ci: Int = 0;
  while<18> ci < 18 {
    Ttt::iput(results, 8 + ci, Ttt::iget(losses, ci));
    mut ci with ci + 1;
  }
  Ttt::iput(results, 26, wsum_f);
  Ttt::iput(results, 27, whash_f);
  let fd = Floor::openat(-100, "ttt.results\0"::String, 577, 420);
  Floor::write_bytes(fd, results, 224);
  Floor::close(fd);

  // ── Witnesses read into locals BEFORE release (the Fed law). ──
  let outc_empty = Ttt::lane(outc, 0::usize);
  let l_fw  = Ttt::lane(best, 52::usize);    let o_fw  = Ttt::lane(outc, 52::usize);
  let l_wob = Ttt::lane(best, 116::usize);   let o_wob = Ttt::lane(outc, 116::usize);
  let l_b2d = Ttt::lane(best, 176::usize);   let o_b2d = Ttt::lane(outc, 176::usize);
  let l_bbl = Ttt::lane(best, 68::usize);    let o_bbl = Ttt::lane(outc, 68::usize);
  let l_de  = Ttt::lane(best, 4256::usize);  let o_de  = Ttt::lane(outc, 4256::usize);
  let ldom  = Ttt::lane(census, 0::usize);
  let nwin  = Ttt::lane(census, 1::usize);
  let nblk  = Ttt::lane(census, 2::usize);
  let nsize = Ttt::lane(census, 3::usize);
  let loss0 = Ttt::iget(losses, 0);
  let lossf = Ttt::iget(losses, conv1);
  let sums_nz = Ttt::nonzero_in(sums, 18);
  // ── TTT-4: the 18-word loss trajectory (checkpoint-anchored; NON-monotone).
  //    Read from `losses` (still mapped) BEFORE release — the Fed law. ──
  let c17 = Ttt::first(Ttt::bad(Ttt::iget(losses, 0),  4792, 17),
            Ttt::first(Ttt::bad(Ttt::iget(losses, 1),   272, 17),
            Ttt::first(Ttt::bad(Ttt::iget(losses, 2),   136, 17),
            Ttt::first(Ttt::bad(Ttt::iget(losses, 3),   200, 17),
            Ttt::first(Ttt::bad(Ttt::iget(losses, 4),    99, 17),
            Ttt::first(Ttt::bad(Ttt::iget(losses, 5),    89, 17),
            Ttt::first(Ttt::bad(Ttt::iget(losses, 6),    66, 17),
            Ttt::first(Ttt::bad(Ttt::iget(losses, 7),    34, 17),
            Ttt::first(Ttt::bad(Ttt::iget(losses, 8),    42, 17),
            Ttt::first(Ttt::bad(Ttt::iget(losses, 9),    10, 17),
            Ttt::first(Ttt::bad(Ttt::iget(losses, 10),   15, 17),
            Ttt::first(Ttt::bad(Ttt::iget(losses, 11),   10, 17),
            Ttt::first(Ttt::bad(Ttt::iget(losses, 12),    8, 17),
            Ttt::first(Ttt::bad(Ttt::iget(losses, 13),    1, 17),
            Ttt::first(Ttt::bad(Ttt::iget(losses, 14),    1, 17),
            Ttt::first(Ttt::bad(Ttt::iget(losses, 15),   13, 17),
            Ttt::first(Ttt::bad(Ttt::iget(losses, 16),   25, 17),
                       Ttt::bad(Ttt::iget(losses, 17),    0, 17))))))))))))))))));

  Alloc::os_release(region);

  // ── TTT-1: empty-board outcome is a draw. ──
  let c10 = Ttt::bad(outc_empty, 0, 10);
  // ── TTT-1: the 5 named labels + outcomes match §A, AND label domain = 2423. ──
  let c11 = Ttt::first(Ttt::bad(l_fw, 6, 11),
            Ttt::first(Ttt::bad(o_fw, 1, 11),
            Ttt::first(Ttt::bad(l_wob, 5, 11),
            Ttt::first(Ttt::bad(o_wob, 1, 11),
            Ttt::first(Ttt::bad(l_b2d, 8, 11),
            Ttt::first(Ttt::bad(o_b2d, 0, 11),
            Ttt::first(Ttt::bad(l_bbl, 6, 11),
            Ttt::first(Ttt::bad(o_bbl, 0 - 1, 11),
            Ttt::first(Ttt::bad(l_de, 8, 11),
            Ttt::first(Ttt::bad(o_de, 0, 11),
                       Ttt::bad(ldom, 2423, 11)))))))))));
  // ── TTT-2: dataset size 2010 (census AND build agree). ──
  let c12 = Ttt::first(Ttt::bad(nsize, 2010, 12), Ttt::bad(nex, 2010, 12));
  // ── TTT-2: the 1498 win / 512 block split. ──
  let c13 = Ttt::first(Ttt::bad(nwin, 1498, 13), Ttt::bad(nblk, 512, 13));
  // ── TTT-3: the epoch-0 closed-form loss Σ(|legal|−1) = 4792. ──
  let c14 = Ttt::bad(loss0, 4792, 14);
  // ── TTT-4: converged exactly (loss 0), by the closed epoch 17. ──
  let c15 = Ttt::bad(lossf, 0, 15);
  let c16 = Ttt::bad(conv1, 17, 16);
  // (c17 — the loss trajectory — computed above, before release.)
  // ── TTT-5: policy plays the perfect move on all 2010. ──
  let c18 = Ttt::bad(policy1, 2010, 18);
  // ── TTT-6: every per-epoch weight-sum is exactly 0. ──
  let c19 = Ttt::bad(sums_nz, 0, 19);
  // ── TTT-7: the two runs are byte-identical (final Wh + loss curve + count). ──
  let c20 = Ttt::first(Ttt::bad(wh_diff, 0, 20),
            Ttt::first(Ttt::bad(curve_diff, 0, 20),
            Ttt::first(Ttt::bad(conv2, conv1, 20),
                       Ttt::bad(policy2, policy1, 20))));

  // The verdict fold — first failing check names itself (10..20), else 42.
  let v0  = c10;
  let v1  = Ttt::first(v0,  c11);
  let v2  = Ttt::first(v1,  c12);
  let v3  = Ttt::first(v2,  c13);
  let v4  = Ttt::first(v3,  c14);
  let v5  = Ttt::first(v4,  c15);
  let v6  = Ttt::first(v5,  c16);
  let v7  = Ttt::first(v6,  c17);
  let v8  = Ttt::first(v7,  c18);
  let v9  = Ttt::first(v8,  c19);
  let verdict = Ttt::first(v9, c20);
  match verdict == 0 {
    true  -> 42
    false -> verdict
  }
}
