// Probes — the CkLang-native `test fn` surface of the ttt_selfplay stone, at finer
// grain than Main's exit chain. In seven parts: (1) base-3 DECODE reproduces a
// board's cells; (2) per-code CLASSIFICATION on named boards; (3) the retrograde
// JUDGE reproduces the design's named outcomes/best-moves + the empty-board draw;
// (4) the GREEDY policy over a hand-built Q row picks the argmax (first-max-wins,
// ties -> lowest); (5) the GAME-0 hand-worked self-play update (tables.md §2):
// after one game from (root 0, forced 0) exactly Q[637,6]=+1 and Q[151,5]=-1 are
// written (the terminal signal propagated one negamax step); (6) the FNV-1a-64
// fingerprint on the cross-checked [1,2,3]; (7) CONVERGENCE: the full 5-sweep
// exploring-starts run is outcome-optimal on all 4520 states, the named greedy
// moves agree with the JUDGE, the learned Q-rows match design.md, and the
// reachable-row DV hash is exact. Every test PASSES.
//
// THE PER-MODULE MEMORY WALL: a `test fn` may `os_acquire`/`Floor::store` and call
// CROSS-MODULE kernels that load/store; every region READ routes through
// `Ttt::lane`/`iget` (one module boundary away). NO `/`, NO `%`, NO float, NO new
// intrinsic.

mod Probes

// ── (1) base-3 decode ─────────────────────────────────────────────────────────

// code 220 = XX.|OO.|... = cells [1,1,0,2,2,0,0,0,0] (220 = 1 + 3 + 2·27 + 2·81).
test fn decode_reproduces_base3_digits() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let pow3  = Alloc::slice(region, 0::usize, 72::usize);
  let cells = Alloc::slice(region, 72::usize, 72::usize);
  Ttt::fill_pow3(pow3);
  Ttt::decode(cells, pow3, 220);
  Assert::equal(Ttt::lane(cells, 0::usize), 1, "code 220 cell0 = X (1)");
  Assert::equal(Ttt::lane(cells, 1::usize), 1, "code 220 cell1 = X (1)");
  Assert::equal(Ttt::lane(cells, 2::usize), 0, "code 220 cell2 = empty");
  Assert::equal(Ttt::lane(cells, 3::usize), 2, "code 220 cell3 = O (2)");
  Assert::equal(Ttt::lane(cells, 4::usize), 2, "code 220 cell4 = O (2)");
  Assert::equal(Ttt::lane(cells, 5::usize), 0, "code 220 cell5 = empty");
  Ttt::decode(cells, pow3, 0);
  Assert::equal(Ttt::lane(cells, 0::usize), 0, "code 0 cell0 = empty");
  Assert::equal(Ttt::lane(cells, 8::usize), 0, "code 0 cell8 = empty");
  Alloc::os_release(region);
}

// ── (2) per-code classification on named boards ───────────────────────────────

// forced_win_top (code 220): X to move, legal, non-terminal, 5 empty cells.
test fn classify_forced_win_top() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let pow3  = Alloc::slice(region, 0::usize, 72::usize);
  let lines = Alloc::slice(region, 72::usize, 192::usize);
  let cells = Alloc::slice(region, 264::usize, 72::usize);
  Ttt::fill_pow3(pow3);
  Ttt::fill_lines(lines);
  Ttt::decode(cells, pow3, 220);
  Assert::equal(Ttt::to_move(cells), 1, "code 220 X to move");
  Assert::equal(Ttt::is_legal(cells, lines), 1, "code 220 legal");
  Assert::equal(Ttt::is_terminal(cells, lines), 0, "code 220 non-terminal");
  Assert::equal(Ttt::count_of(cells, 0), 5, "code 220 has 5 empty cells");
  // center_open (code 81 = ...|.X.|...): O to move.
  Ttt::decode(cells, pow3, 81);
  Assert::equal(Ttt::to_move(cells), 2, "code 81 O to move");
  Assert::equal(Ttt::is_legal(cells, lines), 1, "code 81 legal");
  Alloc::os_release(region);
}

// ── (3) the retrograde JUDGE vs the design's named states ─────────────────────

test fn judge_reproduces_named_outcomes_and_empty_draw() effect Assert {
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
  // empty board draws under perfect play.
  Assert::equal(Ttt::lane(outc, 0::usize), 0, "empty board draws (0)");
  // forced_win_top (220): take the column win at cell 2, X wins (+1).
  Assert::equal(Ttt::lane(best, 220::usize), 2, "forced_win_top best = 2");
  Assert::equal(Ttt::lane(outc, 220::usize), 1, "forced_win_top outcome = +1");
  // forced_block (764 = OO.|X..|X..): already lost, best 2, outcome -1.
  Assert::equal(Ttt::lane(best, 764::usize), 2, "forced_block best = 2");
  Assert::equal(Ttt::lane(outc, 764::usize), 0 - 1, "forced_block outcome = -1");
  // center_open (81): O draws by taking a corner at 0.
  Assert::equal(Ttt::lane(best, 81::usize), 0, "center_open best = 0");
  Assert::equal(Ttt::lane(outc, 81::usize), 0, "center_open outcome = 0");
  // o_to_move_block (58 = XX.|O..|...): already lost, best 2, outcome -1.
  Assert::equal(Ttt::lane(best, 58::usize), 2, "o_to_move_block best = 2");
  Assert::equal(Ttt::lane(outc, 58::usize), 0 - 1, "o_to_move_block outcome = -1");
  Alloc::os_release(region);
}

// ── (4) the greedy policy over a hand-built Q row ─────────────────────────────

// From the empty board (code 0, all cells legal) a hand-built Q row [0,-1,1,0,0,0,0,0,0]
// has its argmax at cell 2 (+1). A second row [-1,0,0,0,0,0,0,0,0] (cell 0 = -1, rest 0)
// picks cell 1 (first-max-wins over a negative seed). An all-zero row picks cell 0.
test fn greedy_argmax_first_max_wins() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let pow3  = Alloc::slice(region, 0::usize, 72::usize);
  let cells = Alloc::slice(region, 72::usize, 72::usize);
  let q     = Alloc::slice(region, 144::usize, 288::usize);   // >= 9 lanes (code 0 row)
  Ttt::fill_pow3(pow3);
  Ttt::decode(cells, pow3, 0);
  // all-zero row: ties -> lowest cell index 0.
  Assert::equal(Ttt::greedy_move(q, cells, 0), 0, "all-zero row -> cell 0 (tie, lowest)");
  // winning cell 2.
  Ttt::iput(q, 1, 0 - 1);
  Ttt::iput(q, 2, 1);
  Assert::equal(Ttt::greedy_move(q, cells, 0), 2, "argmax at the +1 cell (2)");
  // negative seed at cell 0, zero at cell 1 -> cell 1 (strict > over the seed).
  Ttt::iput(q, 1, 0);
  Ttt::iput(q, 2, 0);
  Ttt::iput(q, 0, 0 - 1);
  Assert::equal(Ttt::greedy_move(q, cells, 0), 1, "first strictly-greater cell (1) beats the -1 seed");
  Alloc::os_release(region);
}

// ── (5) the game-0 hand-worked self-play update (tables.md §2) ────────────────

// One self-play game from (root 0, forced move 0), greedy continuation over the
// zero table: X wins at ply 6 (637 -> 1366). Backward negamax (alpha=1) writes
// EXACTLY Q[637,6]=+1 and Q[151,5]=-1; every other target on the path stays 0
// (the children's max is still 0 — the terminal signal has propagated one step).
test fn game0_backward_update_writes_two_entries() effect Assert {
  let region = Alloc::os_acquire(1500000::usize);
  let pow3   = Alloc::slice(region, 0::usize, 72::usize);
  let lines  = Alloc::slice(region, 72::usize, 192::usize);
  let gcells = Alloc::slice(region, 264::usize, 72::usize);
  let ncells = Alloc::slice(region, 336::usize, 72::usize);
  let traj   = Alloc::slice(region, 408::usize, 288::usize);
  let q      = Alloc::slice(region, 696::usize, 1417176::usize);
  Ttt::fill_pow3(pow3);
  Ttt::fill_lines(lines);
  let nply = Ttt::play_and_update(q, pow3, lines, gcells, ncells, traj, 0, 0, 1);
  Assert::equal(nply, 7, "game 0 is 7 plies (X wins at 637 -> 1366)");
  Assert::equal(Ttt::iget(q, 637 * 9 + 6), 1, "Q[637,6] = +1 (X completes the line)");
  Assert::equal(Ttt::iget(q, 151 * 9 + 5), 0 - 1, "Q[151,5] = -1 (O moved into the losing 637)");
  Assert::equal(Ttt::iget(q, 70 * 9 + 4), 0, "Q[70,4] = 0 (child max still 0)");
  Assert::equal(Ttt::iget(q, 0 * 9 + 0), 0, "Q[0,0] = 0 (root target still 0)");
  Alloc::os_release(region);
}

// ── (6) the FNV-1a-64 fingerprint ─────────────────────────────────────────────

// FNV-1a-64 (offset basis 1469598103934665603, prime 1099511628211) on [1,2,3]
// matches emulate.py's fnv1a: -6875869291373882723 as a signed Int.
test fn fnv_of_small_vector_matches_reference() effect Assert {
  let region = Alloc::os_acquire(4096::usize);
  let v = Alloc::slice(region, 0::usize, 24::usize);   // 3 lanes
  Ttt::iput(v, 0, 1);
  Ttt::iput(v, 1, 2);
  Ttt::iput(v, 2, 3);
  Assert::equal(Ttt::fnv_region(v, 0, 3), 0 - 6875869291373882723, "FNV-1a-64 of [1,2,3]");
  Alloc::os_release(region);
}

// ── (7) CONVERGENCE — the full 5-sweep exploring-starts run ───────────────────

// The whole-pipeline proof: sweep the JUDGE, run 5 exploring-starts sweeps of
// self-play, then (a) the greedy policy is outcome-optimal on all 4520 reachable
// states, (b) the named greedy moves agree with the JUDGE, (c) the learned Q-rows
// match design.md, and (d) the reachable-row DV hash is exact (4059275760441932967).
test fn converges_to_optimal_and_matches_the_dv_hash() effect Assert {
  let region = Alloc::os_acquire(2000000::usize);
  let pow3   = Alloc::slice(region, 0::usize, 72::usize);
  let lines  = Alloc::slice(region, 72::usize, 192::usize);
  let cells  = Alloc::slice(region, 264::usize, 72::usize);
  let gcells = Alloc::slice(region, 336::usize, 72::usize);
  let ncells = Alloc::slice(region, 408::usize, 72::usize);
  let traj   = Alloc::slice(region, 480::usize, 288::usize);
  let outc   = Alloc::slice(region, 768::usize, 157464::usize);
  let dist   = Alloc::slice(region, 158232::usize, 157464::usize);
  let best   = Alloc::slice(region, 315696::usize, 157464::usize);
  let q      = Alloc::slice(region, 473160::usize, 1417176::usize);
  Ttt::fill_pow3(pow3);
  Ttt::fill_lines(lines);
  Ttt::sweep(pow3, lines, cells, outc, dist, best);   // the JUDGE (grading only)

  let mut sw: Int = 0;
  while<5> sw < 5 {
    Ttt::train_sweep(q, pow3, lines, cells, gcells, ncells, traj);
    sw with mut sw + 1;
  }

  // (a) outcome-optimal on ALL reachable non-terminal states.
  Assert::equal(Ttt::outcome_optimal_count(q, pow3, lines, cells, outc), 4520,
    "greedy is outcome-optimal on all 4520 reachable states");

  // (b)/(c) named greedy moves + learned Q-rows (design.md §named).
  Ttt::decode(cells, pow3, 220);
  Assert::equal(Ttt::greedy_move(q, cells, 220), 2, "forced_win_top: greedy plays 2 (the win)");
  Assert::equal(Ttt::iget(q, 220 * 9 + 2), 1,     "Q[220,2] = +1 (the winning completion)");
  Assert::equal(Ttt::iget(q, 220 * 9 + 6), 0 - 1, "Q[220,6] = -1 (a losing move)");
  Ttt::decode(cells, pow3, 81);
  Assert::equal(Ttt::greedy_move(q, cells, 81), 0, "center_open: greedy plays 0 (a drawing corner)");
  Assert::equal(Ttt::iget(q, 81 * 9 + 0), 0,     "Q[81,0] = 0 (draw)");
  Assert::equal(Ttt::iget(q, 81 * 9 + 1), 0 - 1, "Q[81,1] = -1 (an edge loses)");

  // (d) the reachable-row DV hash.
  Assert::equal(Ttt::fnv_reachable(q, pow3, lines, cells), 4059275760441932967,
    "reachable-row FNV hash is the DV anchor");
  Alloc::os_release(region);
}
