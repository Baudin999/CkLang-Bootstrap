// tensor_ttt — the tic-tac-toe perfect-play stone (phase-2 of the ml-challenges
// track). THIS FILE is the DATA-GENERATION half (slice 1 of 2): it proves the
// perfect-play LABELS (TTT-1) and the tactical DATASET (TTT-2), the frozen ground
// truth the training half will learn. The TRAINING claims TTT-3..7 (the frozen
// ReLU conjunction layer + multi-class margin head, loss → 0 by epoch 17, policy
// 2010/2010, determinism) arrive in the NEXT slice, over these same tables.
//
// EVERYTHING is pure CkLang over the tiny floor: a board is a base-3 integer in
// [0, 19683); the sweep is a FIXED-BOUND retrograde DP — a SINGLE descending
// `while<19683>` (a child board's code is strictly greater than its parent's, so
// one descending pass settles every child before its parent — NO recursion, NO
// ply loop). The ranking key is (outcome, −outcome·dist), maximised with a strict
// `>` so ties break to the lowest cell index. NO `/`, NO `%`, NO float, NO new
// intrinsic, NO floor change. Full encoding/sweep/dataset prose in Ttt.ckh; the
// native `test fn` surface in Probes.ck.
//
// ─── THE HAND TABLE (tables.md §A — the anchors the sweep must reproduce) ──────
//   name            board          code   label  outcome
//   forced_win      XOO|X..|...      52     6      +1   (complete the column at 6)
//   win_over_block  OO.|XX.|...     116     5      +1   (take the win, ignore the block)
//   block_to_draw   OXX|.O.|...     176     8       0   (block the diagonal, draw)
//   block_but_lost  OXX|O..|...      68     6      −1   (block slowest, already lost)
//   draw_endgame    OOX|XXO|OX.    4256     8       0   (forced last move; NOT tactical)
//   outcome(empty board 0) = 0 (perfect play draws).
//   label domain (legal X-to-move non-terminal) = 2423; total legal states = 5478.
//   dataset (tactical X-to-move) = 2010 = 1498 win + 512 block, ascending code order
//   (first member code 52, last 18912).
//
// ─── THE EXIT CHAIN (first-failure-wins; TTT-3..7 land next slice) ─────────────
//   42 — TTT-1 and TTT-2 all held (this slice's partial chain).
//   10 — TTT-1: empty-board outcome ≠ 0 (draw).
//   11 — TTT-1: a named label/outcome ≠ the §A hand table, OR label domain ≠ 2423.
//   12 — TTT-2: dataset size ≠ 2010.
//   13 — TTT-2: win/block split ≠ 1498/512.

mod Main

fn main() -> Int {
  let region = Alloc::os_acquire(800000::usize);
  // The constant tables + a reused per-code decode scratch.
  let pow3    = Alloc::slice(region, 0::usize, 72::usize);       // 3^0 .. 3^8
  let lines   = Alloc::slice(region, 72::usize, 192::usize);     // 8 lines × 3
  let cells   = Alloc::slice(region, 264::usize, 72::usize);     // decode scratch (9)
  // The per-code tables (19683 Int lanes each); mmap zeroes them, the sweep writes
  // every legal code, illegal codes stay 0 (never read as a child).
  let outc    = Alloc::slice(region, 336::usize, 157464::usize);
  let dist    = Alloc::slice(region, 157800::usize, 157464::usize);
  let best    = Alloc::slice(region, 315264::usize, 157464::usize);
  let results = Alloc::slice(region, 472728::usize, 128::usize); // dataset census

  Ttt::fill_pow3(pow3);
  Ttt::fill_lines(lines);
  Ttt::sweep(pow3, lines, cells, outc, dist, best);
  Ttt::count_dataset(pow3, lines, cells, results);

  // Witnesses (read into locals BEFORE release — the Fed law).
  let outc_empty = Ttt::lane(outc, 0::usize);
  let l_fw  = Ttt::lane(best, 52::usize);    let o_fw  = Ttt::lane(outc, 52::usize);
  let l_wob = Ttt::lane(best, 116::usize);   let o_wob = Ttt::lane(outc, 116::usize);
  let l_b2d = Ttt::lane(best, 176::usize);   let o_b2d = Ttt::lane(outc, 176::usize);
  let l_bbl = Ttt::lane(best, 68::usize);    let o_bbl = Ttt::lane(outc, 68::usize);
  let l_de  = Ttt::lane(best, 4256::usize);  let o_de  = Ttt::lane(outc, 4256::usize);
  let ldom  = Ttt::lane(results, 0::usize);
  let nwin  = Ttt::lane(results, 1::usize);
  let nblk  = Ttt::lane(results, 2::usize);
  let nsize = Ttt::lane(results, 3::usize);

  Alloc::os_release(region);

  // ── TTT-1: empty-board outcome is a draw. ──
  let c10 = Ttt::bad(outc_empty, 0, 10);
  // ── TTT-1: the 5 named labels + outcomes match the §A hand table, AND the label
  //    domain (legal X-to-move non-terminal) counts exactly 2423 (folded here). ──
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
  // ── TTT-2: the tactical dataset is exactly 2010 states … ──
  let c12 = Ttt::bad(nsize, 2010, 12);
  // ── … split 1498 win / 512 block. ──
  let c13 = Ttt::first(Ttt::bad(nwin, 1498, 13), Ttt::bad(nblk, 512, 13));

  // The verdict fold — first failing check names itself (10..13), else 42.
  let v0 = c10;
  let v1 = Ttt::first(v0, c11);
  let v2 = Ttt::first(v1, c12);
  let verdict = Ttt::first(v2, c13);
  match verdict == 0 {
    true  -> 42
    false -> verdict
  }
}
