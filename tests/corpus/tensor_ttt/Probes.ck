// Probes — the CkLang-native `test fn` surface of the tensor_ttt DATA-GENERATION
// half, at finer grain than Main's exit chain. In four parts: (1) the base-3
// DECODE reproduces a board's cells; (2) the per-code CLASSIFICATION (to-move,
// legality, terminality, immediate-win/threat geometry) on named boards; (3) the
// full retrograde SWEEP reproduces the 5 §A hand-table labels/outcomes and the
// empty-board draw; (4) the tactical DATASET census (size 2010 = 1498 win + 512
// block, label domain 2423, first/last member codes 52/18912). Every test PASSES.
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
test fn decode_reproduces_base3_digits() {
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
test fn classify_forced_win() {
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
test fn classify_win_over_block() {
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

test fn sweep_reproduces_named_labels_and_empty_draw() {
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

test fn dataset_counts_and_endpoints() {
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
