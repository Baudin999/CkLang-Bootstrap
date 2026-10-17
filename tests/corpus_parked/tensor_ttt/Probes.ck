// Probes — the CkLang-native `test fn` surface of the tensor_ttt stone, at finer
// grain than Main's exit chain. In eight parts: (1) the base-3 DECODE reproduces a
// board's cells; (2) the per-code CLASSIFICATION (to-move, legality, terminality,
// immediate-win/threat geometry) on named boards; (3) the full retrograde SWEEP
// reproduces the 5 §A hand-table labels/outcomes and the empty-board draw; (4) the
// tactical DATASET census (size 2010 = 1498 win + 512 block, label domain 2423,
// first/last member codes 52/18912); (5) the FROZEN conjunction layer fires unit 22
// ALONE on code 52 (§B step 0); (6) the step-0 margin UPDATE writes column 22 =
// [+4 at 6, −1 at 4,5,7,8] with Σ Wh = 0; (7) the epoch-0 closed-form LOSS 4792; (8)
// the FNV-1a-64 fingerprint on a cross-checked vector. Every test PASSES.
//
// THE PER-MODULE MEMORY WALL (the `Att.ckh`/`Xor.ckh` erratum, plan_training.md
// §6.5). A `test fn` may `os_acquire`/`Floor::store` directly and may call a
// CROSS-MODULE kernel that loads/stores (`Ttt::decode`/`sweep`/`count_dataset`/
// classifiers) — those LOWER and run green. What still walls is a `Floor::load`
// emitted in THIS module; so every region READ routes through `Ttt::lane` (one
// module boundary away). NO `/`, NO `%`, NO float, NO new intrinsic.

mod Probes

// ── (1) base-3 decode ─────────────────────────────────────────────────────────

// code 52 = XOO|X..|... = cells [1,2,2,1,0,0,0,0,0] (52 = 1 + 2·3 + 2·9 + 1·27).
test fn decode_reproduces_base3_digits() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let pow3  = Alloc::slice(region, 0::usize, 72::usize);
  let cells = Alloc::slice(region, 72::usize, 72::usize);
  Ttt::fill_pow3(pow3);
  Ttt::decode(cells, pow3, 52);
  Assert::equal(Ttt::lane(cells, 0::usize), 1, "code 52 cell0 = X (1)");
  Assert::equal(Ttt::lane(cells, 1::usize), 2, "code 52 cell1 = O (2)");
  Assert::equal(Ttt::lane(cells, 2::usize), 2, "code 52 cell2 = O (2)");
  Assert::equal(Ttt::lane(cells, 3::usize), 1, "code 52 cell3 = X (1)");
  Assert::equal(Ttt::lane(cells, 4::usize), 0, "code 52 cell4 = empty");
  Assert::equal(Ttt::lane(cells, 8::usize), 0, "code 52 cell8 = empty");
  // code 0 = the empty board: all nine digits 0.
  Ttt::decode(cells, pow3, 0);
  Assert::equal(Ttt::lane(cells, 0::usize), 0, "code 0 cell0 = empty");
  Assert::equal(Ttt::lane(cells, 8::usize), 0, "code 0 cell8 = empty");
  Alloc::os_release(region);
}

// ── (2) per-code classification on named boards ───────────────────────────────

// forced_win (code 52): X to move, legal, non-terminal, X has an immediate win on
// the 0-3-6 column (two X + empty at 6), 5 empty cells.
test fn classify_forced_win() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let pow3  = Alloc::slice(region, 0::usize, 72::usize);
  let lines = Alloc::slice(region, 72::usize, 192::usize);
  let cells = Alloc::slice(region, 264::usize, 72::usize);
  Ttt::fill_pow3(pow3);
  Ttt::fill_lines(lines);
  Ttt::decode(cells, pow3, 52);
  Assert::equal(Ttt::to_move(cells), 1, "code 52 X to move");
  Assert::equal(Ttt::is_legal(cells, lines), 1, "code 52 legal");
  Assert::equal(Ttt::is_terminal(cells, lines), 0, "code 52 non-terminal");
  Assert::equal(Ttt::two_empty(cells, lines, 1), 1, "code 52 X has an immediate win");
  Assert::equal(Ttt::has_line(cells, lines, 1), 0, "code 52 no completed line yet");
  Assert::equal(Ttt::count_of(cells, 0), 5, "code 52 has 5 empty cells");
  Alloc::os_release(region);
}

// win_over_block (code 116 = OO.|XX.|...): X can win on 3-4-5 AND O threatens on
// 0-1-2 — BOTH `two_empty` predicates fire; the win takes priority in the census.
test fn classify_win_over_block() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let pow3  = Alloc::slice(region, 0::usize, 72::usize);
  let lines = Alloc::slice(region, 72::usize, 192::usize);
  let cells = Alloc::slice(region, 264::usize, 72::usize);
  Ttt::fill_pow3(pow3);
  Ttt::fill_lines(lines);
  Ttt::decode(cells, pow3, 116);
  Assert::equal(Ttt::to_move(cells), 1, "code 116 X to move");
  Assert::equal(Ttt::is_legal(cells, lines), 1, "code 116 legal");
  Assert::equal(Ttt::two_empty(cells, lines, 1), 1, "code 116 X has an immediate win (row 3-4-5)");
  Assert::equal(Ttt::two_empty(cells, lines, 2), 1, "code 116 O threatens (row 0-1-2)");
  Alloc::os_release(region);
}

// ── (3) the full retrograde sweep vs the §A hand table ────────────────────────

test fn sweep_reproduces_named_labels_and_empty_draw() effect Assert {
  let region = Alloc::os_acquire(800000::usize);
  let pow3  = Alloc::slice(region, 0::usize, 72::usize);
  let lines = Alloc::slice(region, 72::usize, 192::usize);
  let cells = Alloc::slice(region, 264::usize, 72::usize);
  let outc  = Alloc::slice(region, 336::usize, 157464::usize);
  let dist  = Alloc::slice(region, 157800::usize, 157464::usize);
  let best  = Alloc::slice(region, 315264::usize, 157464::usize);
  Ttt::fill_pow3(pow3);
  Ttt::fill_lines(lines);
  Ttt::sweep(pow3, lines, cells, outc, dist, best);
  // outcome(empty board) = 0 (perfect play draws).
  Assert::equal(Ttt::lane(outc, 0::usize), 0, "empty board draws under perfect play");
  // forced_win: take the column win at 6, X wins (+1).
  Assert::equal(Ttt::lane(best, 52::usize), 6, "forced_win label = 6");
  Assert::equal(Ttt::lane(outc, 52::usize), 1, "forced_win outcome = +1");
  // win_over_block: take the win at 5, ignore the block — X wins (+1).
  Assert::equal(Ttt::lane(best, 116::usize), 5, "win_over_block label = 5 (take the win)");
  Assert::equal(Ttt::lane(outc, 116::usize), 1, "win_over_block outcome = +1");
  // block_to_draw: block the diagonal at 8, game draws (0).
  Assert::equal(Ttt::lane(best, 176::usize), 8, "block_to_draw label = 8");
  Assert::equal(Ttt::lane(outc, 176::usize), 0, "block_to_draw outcome = 0");
  // block_but_lost: block slowest at 6, but X is already lost (−1).
  Assert::equal(Ttt::lane(best, 68::usize), 6, "block_but_lost label = 6");
  Assert::equal(Ttt::lane(outc, 68::usize), 0 - 1, "block_but_lost outcome = −1");
  // draw_endgame: forced last move 8, draws — label-gen only (not tactical).
  Assert::equal(Ttt::lane(best, 4256::usize), 8, "draw_endgame label = 8 (forced)");
  Assert::equal(Ttt::lane(outc, 4256::usize), 0, "draw_endgame outcome = 0");
  Alloc::os_release(region);
}

// ── (4) the tactical dataset census ───────────────────────────────────────────

test fn dataset_counts_and_endpoints() effect Assert {
  let region  = Alloc::os_acquire(65536::usize);
  let pow3    = Alloc::slice(region, 0::usize, 72::usize);
  let lines   = Alloc::slice(region, 72::usize, 192::usize);
  let cells   = Alloc::slice(region, 264::usize, 72::usize);
  let results = Alloc::slice(region, 336::usize, 128::usize);
  Ttt::fill_pow3(pow3);
  Ttt::fill_lines(lines);
  Ttt::count_dataset(pow3, lines, cells, results);
  Assert::equal(Ttt::lane(results, 0::usize), 2423, "label domain (legal X-to-move non-terminal) = 2423");
  Assert::equal(Ttt::lane(results, 1::usize), 1498, "win states = 1498");
  Assert::equal(Ttt::lane(results, 2::usize), 512, "block states = 512");
  Assert::equal(Ttt::lane(results, 3::usize), 2010, "dataset size = 1498 + 512 = 2010");
  Assert::equal(Ttt::lane(results, 4::usize), 52, "first dataset code (ascending) = 52");
  Assert::equal(Ttt::lane(results, 5::usize), 18912, "last dataset code (ascending) = 18912");
  Alloc::os_release(region);
}

// ── (5) the FROZEN conjunction layer (TTT-3) ──────────────────────────────────

// code 52 = XOO|X..|... fires EXACTLY one frozen unit — k=22 = unit(t=6,u=0,v=3,X):
// cells 0,3 hold X and target 6 is empty (tables.md §B step 0). No other unit fires.
test fn frozen_layer_fires_unit_22_alone_on_code_52() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let pow3  = Alloc::slice(region, 0::usize, 72::usize);
  let lines = Alloc::slice(region, 72::usize, 192::usize);
  let units = Alloc::slice(region, 264::usize, 1536::usize);
  let cells = Alloc::slice(region, 1800::usize, 72::usize);
  let h     = Alloc::slice(region, 1872::usize, 384::usize);   // 48 hidden lanes
  Ttt::fill_pow3(pow3);
  Ttt::fill_lines(lines);
  Ttt::fill_units(lines, units);
  Ttt::decode(cells, pow3, 52);
  Ttt::hidden_into(cells, units, h, 0);
  Assert::equal(Ttt::iget(h, 22), 1, "code 52 fires unit 22 (X can complete 0-3-6 at cell 6)");
  Assert::equal(Ttt::iget(h, 23), 0, "unit 23 (the O version of 0-3-6) does NOT fire");
  Assert::equal(Ttt::iget(h, 46), 0, "unit 46 (anti-diagonal at 6) does NOT fire");
  // exactly ONE unit fires: sum over all 48 hidden lanes == 1.
  let mut k: Int = 0;
  let mut fired: Int = 0;
  while<48> k < 48 {
    mut fired with fired + Ttt::iget(h, k);
    mut k with k + 1;
  }
  Assert::equal(fired, 1, "exactly one frozen unit fires on code 52");
  Alloc::os_release(region);
}

// ── (6) the step-0 margin update (TTT-3/TTT-6) ────────────────────────────────

// One online step on code 52 (y=6, legal {4,5,6,7,8}, unit 22) from Wh=0 writes
// column 22 to [+4 at cell 6, −1 at 4,5,7,8], 0 elsewhere — the balanced update
// dz = [·,·,·,·,+1,+1,−4,+1,+1] (tables.md §B step 0), column sum 0 (TTT-6).
test fn step0_update_writes_column_22() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let pow3  = Alloc::slice(region, 0::usize, 72::usize);
  let lines = Alloc::slice(region, 72::usize, 192::usize);
  let units = Alloc::slice(region, 264::usize, 1536::usize);
  let cells = Alloc::slice(region, 1800::usize, 72::usize);
  let ex    = Alloc::slice(region, 1872::usize, 472::usize);    // one record (59 lanes)
  let z     = Alloc::slice(region, 2344::usize, 72::usize);
  let dz    = Alloc::slice(region, 2416::usize, 72::usize);
  let wh    = Alloc::slice(region, 2488::usize, 3456::usize);   // head 9×48 (zeroed)
  Ttt::fill_pow3(pow3);
  Ttt::fill_lines(lines);
  Ttt::fill_units(lines, units);
  Ttt::decode(cells, pow3, 52);
  // Build the single example record: code 52, label 6, cells, frozen features.
  Ttt::iput(ex, 0, 52);
  Ttt::iput(ex, 1, 6);
  Ttt::iput(ex, 2, Ttt::iget(cells, 0));  Ttt::iput(ex, 3, Ttt::iget(cells, 1));
  Ttt::iput(ex, 4, Ttt::iget(cells, 2));  Ttt::iput(ex, 5, Ttt::iget(cells, 3));
  Ttt::iput(ex, 6, Ttt::iget(cells, 4));  Ttt::iput(ex, 7, Ttt::iget(cells, 5));
  Ttt::iput(ex, 8, Ttt::iget(cells, 6));  Ttt::iput(ex, 9, Ttt::iget(cells, 7));
  Ttt::iput(ex, 10, Ttt::iget(cells, 8));
  Ttt::hidden_into(cells, units, ex, 11);
  // One online step from Wh = 0.
  Ttt::update_pass(ex, 1, wh, z, dz);
  Assert::equal(Ttt::iget(wh, 6 * 48 + 22), 4,     "Wh[6][22] = +4 (the label cell)");
  Assert::equal(Ttt::iget(wh, 4 * 48 + 22), 0 - 1, "Wh[4][22] = -1 (competitor)");
  Assert::equal(Ttt::iget(wh, 5 * 48 + 22), 0 - 1, "Wh[5][22] = -1 (competitor)");
  Assert::equal(Ttt::iget(wh, 7 * 48 + 22), 0 - 1, "Wh[7][22] = -1 (competitor)");
  Assert::equal(Ttt::iget(wh, 8 * 48 + 22), 0 - 1, "Wh[8][22] = -1 (competitor)");
  Assert::equal(Ttt::iget(wh, 0 * 48 + 22), 0,     "Wh[0][22] = 0 (cell 0 not legal)");
  Assert::equal(Ttt::iget(wh, 6 * 48 + 0),  0,     "column 0 (a non-firing unit) untouched");
  Assert::equal(Ttt::wsum(wh), 0,                  "the balanced update conserves Σ Wh = 0");
  Alloc::os_release(region);
}

// ── (7) the epoch-0 closed-form loss (TTT-3) ──────────────────────────────────

// With Wh = 0 every margin is exactly 1, so loss[0] = Σ(|legal cells| − 1) = 4792
// over the 2010 tactical states (tables.md §B). A whole-pipeline check: sweep +
// dataset build + one forward loss.
test fn epoch0_loss_is_4792_closed_form() effect Assert {
  let region = Alloc::os_acquire(1500000::usize);
  let pow3  = Alloc::slice(region, 0::usize, 72::usize);
  let lines = Alloc::slice(region, 72::usize, 192::usize);
  let units = Alloc::slice(region, 264::usize, 1536::usize);
  let cells = Alloc::slice(region, 1800::usize, 72::usize);
  let outc  = Alloc::slice(region, 1872::usize, 157464::usize);
  let dist  = Alloc::slice(region, 159336::usize, 157464::usize);
  let best  = Alloc::slice(region, 316800::usize, 157464::usize);
  let ex    = Alloc::slice(region, 474264::usize, 949192::usize);
  let z     = Alloc::slice(region, 1423456::usize, 72::usize);
  let wh    = Alloc::slice(region, 1423528::usize, 3456::usize);
  Ttt::fill_pow3(pow3);
  Ttt::fill_lines(lines);
  Ttt::fill_units(lines, units);
  Ttt::sweep(pow3, lines, cells, outc, dist, best);
  let nex = Ttt::build_examples(pow3, lines, units, cells, best, ex);
  Assert::equal(nex, 2010, "dataset build yields 2010 examples");
  Assert::equal(Ttt::total_loss(ex, nex, wh, z), 4792, "epoch-0 loss = Σ(|legal|−1) = 4792");
  Alloc::os_release(region);
}

// ── (8) the FNV-1a-64 fingerprint (TTT-4/TTT-7) ───────────────────────────────

// The weight hash is FNV-1a-64 (offset basis 1469598103934665603, prime
// 1099511628211). On the small vector [1,2,3] it must equal emulate.py's fnv1a —
// -6875869291373882723 as a signed Int (12824940361747389469 unsigned is the
// negative-weight case; here the small vector cross-checks the positive path).
test fn fnv_of_small_vector_matches_reference() effect Assert {
  let region = Alloc::os_acquire(4096::usize);
  let v = Alloc::slice(region, 0::usize, 24::usize);   // 3 lanes
  Ttt::iput(v, 0, 1);
  Ttt::iput(v, 1, 2);
  Ttt::iput(v, 2, 3);
  Assert::equal(Ttt::fnv_region(v, 0, 3), 0 - 6875869291373882723, "FNV-1a-64 of [1,2,3]");
  Alloc::os_release(region);
}
