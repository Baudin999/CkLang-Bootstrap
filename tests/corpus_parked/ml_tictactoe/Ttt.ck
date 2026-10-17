// Ttt — the tic-tac-toe SELF-PLAY Q-learning kernels for the INTERACTIVE TUI.
// COPIED verbatim from `tests/corpus/ttt_selfplay/Ttt.ck` (a corpus app compiles
// only its own dir + stdlib, so the shared kernel is copied, never cross-referenced
// — the C3/C5 stone precedent). Trimmed to the subset the TUI needs: the base-3
// board mechanics (`decode`/`count_of`/`has_line`/`to_move`/`is_legal`/`is_terminal`),
// the learning kernels (`greedy_move`/`negamax_target`/`play_and_update`/`train_sweep`),
// and the one new `encode` helper (board → base-3 code, the inverse of `decode`).
//
// The agent learns game-theoretically OPTIMAL play from its OWN games via
// DETERMINISTIC INTEGER TABULAR NEGAMAX Q-LEARNING (alpha = 1, gamma = 1). NO oracle:
// the retrograde `sweep` / `outc` / `best` JUDGE is GONE — the TUI plays the learned
// Q-table directly. EXPLORING STARTS drives it: every reachable (state, move) pair
// roots one self-play game each sweep (ascending code/cell, greedy continuation,
// backward negamax update). 5 sweeps converge to perfect play — a human draws at best.
//
// The Q-table stores the value to the SIDE-TO-MOVE at each state and covers ALL
// reachable states (both X-to-move and O-to-move), so on the AI's turn `greedy_move`
// already returns the AI's optimal move regardless of whether the AI is X or O — NO
// mark-swap (the negamax convention, design.md).
//
// TRUTH IS Int {0,1}, NOT Bool (the bootstrap-codegen shape): every predicate returns
// Int 0/1 and combines with `*` (and) / `+`/compare (or), never `&&`/`||` inside a
// `while` in a user fn; `match` on a comparison scrutinee is the one branch form.
// `put`/`lane`/`iget`/`iput` are the cross-module memory doorway. NO recursion, NO
// `/`, NO `%`, NO float, NO new intrinsic, NO floor change.

mod Ttt

fn put(r: Region, i: usize, v: Int) -> Unit = Floor::store::<Int>(Floor::address_at(r, i * 8::usize), v)

fn lane(r: Region, i: usize) -> Int = Floor::load::<Int>(Floor::address_at(r, i * 8::usize))

fn iget(r: Region, i: Int) -> Int = lane(r, i::usize)

fn iput(r: Region, i: Int, v: Int) -> Unit = put(r, i::usize, v)

// ── The constant tables ───────────────────────────────────────────────────────

fn fill_pow3(pow3: Region) -> Unit {
  put(pow3, 0::usize, 1);   put(pow3, 1::usize, 3);    put(pow3, 2::usize, 9);
  put(pow3, 3::usize, 27);  put(pow3, 4::usize, 81);   put(pow3, 5::usize, 243);
  put(pow3, 6::usize, 729); put(pow3, 7::usize, 2187); put(pow3, 8::usize, 6561)
}

fn fill_lines(lines: Region) -> Unit {
  put(lines, 0::usize, 0);   put(lines, 1::usize, 1);   put(lines, 2::usize, 2);
  put(lines, 3::usize, 3);   put(lines, 4::usize, 4);   put(lines, 5::usize, 5);
  put(lines, 6::usize, 6);   put(lines, 7::usize, 7);   put(lines, 8::usize, 8);
  put(lines, 9::usize, 0);   put(lines, 10::usize, 3);  put(lines, 11::usize, 6);
  put(lines, 12::usize, 1);  put(lines, 13::usize, 4);  put(lines, 14::usize, 7);
  put(lines, 15::usize, 2);  put(lines, 16::usize, 5);  put(lines, 17::usize, 8);
  put(lines, 18::usize, 0);  put(lines, 19::usize, 4);  put(lines, 20::usize, 8);
  put(lines, 21::usize, 2);  put(lines, 22::usize, 4);  put(lines, 23::usize, 6)
}

// ── Board decode/encode + classification (read the decoded `cells` region) ─────

fn decode(cells: Region, pow3: Region, code: Int) -> Unit {
  let mut j: usize = 0::usize;
  let mut rem: Int = code;
  while<9> j < 9::usize {
    let idx = 8::usize - j;
    let p = lane(pow3, idx);
    let mut d: Int = 0;
    while<3> rem >= p {
      mut rem with rem - p;
      mut d with d + 1;
    }
    put(cells, idx, d);
    mut j with j + 1::usize;
  }
}

// The base-3 code of the decoded board (the inverse of `decode`): the state key the
// Q-table is indexed by. `code = sum_i cells[i] * pow3[i]`.
fn encode(cells: Region, pow3: Region) -> Int {
  let mut code: Int = 0;
  let mut i: Int = 0;
  while<9> i < 9 {
    mut code with code + iget(cells, i) * iget(pow3, i);
    mut i with i + 1;
  }
  code
}

fn count_of(cells: Region, who: Int) -> Int {
  let mut i: usize = 0::usize;
  let mut n: Int = 0;
  while<9> i < 9::usize {
    let v = lane(cells, i);
    mut n with match v == who { true -> n + 1     false -> n };
    mut i with i + 1::usize;
  }
  n
}

fn has_line(cells: Region, lines: Region, who: Int) -> Int {
  let mut l: usize = 0::usize;
  let mut found: Int = 0;
  while<8> l < 8::usize {
    let a = lane(lines, l * 3::usize);
    let b = lane(lines, l * 3::usize + 1::usize);
    let c = lane(lines, l * 3::usize + 2::usize);
    let s = ((match lane(cells, a::usize) == who { true -> 1     false -> 0 })
           + (match lane(cells, b::usize) == who { true -> 1     false -> 0 }))
           + (match lane(cells, c::usize) == who { true -> 1     false -> 0 });
    mut found with match s == 3 { true -> 1     false -> found };
    mut l with l + 1::usize;
  }
  found
}

fn to_move(cells: Region) -> Int {
  let nx = count_of(cells, 1);
  let no = count_of(cells, 2);
  match nx == no {
    true  -> 1
    false -> match nx == no + 1 {
      true  -> 2
      false -> 0
    }
  }
}

fn is_legal(cells: Region, lines: Region) -> Int {
  let m = to_move(cells);
  let xl = has_line(cells, lines, 1);
  let ol = has_line(cells, lines, 2);
  let bad0 = match m == 0 { true -> 1     false -> 0 };
  let bad1 = match xl == 1 { true -> ol     false -> 0 };
  let bad2 = match xl == 1 { true -> match m != 2 { true -> 1     false -> 0 }     false -> 0 };
  let bad3 = match ol == 1 { true -> match m != 1 { true -> 1     false -> 0 }     false -> 0 };
  let anybad = (bad0 + bad1) + (bad2 + bad3);
  match anybad == 0 { true -> 1     false -> 0 }
}

fn is_terminal(cells: Region, lines: Region) -> Int {
  let xl = has_line(cells, lines, 1);
  let ol = has_line(cells, lines, 2);
  let full = match count_of(cells, 0) == 0 { true -> 1     false -> 0 };
  match ((xl + ol) + full) == 0 { true -> 0     false -> 1 }
}

// ── The greedy policy (what the TUI plays) — argmax over LEGAL cells ────────────
// `argmax_{a in legal} Q[code*9 + a]`, first-max-wins (strict `>`, ties -> lowest
// cell index). `code` is the state; `cells` its decoded board (for legality). The
// value stored is to the SIDE-TO-MOVE, so on the AI's turn this returns the AI's
// optimal move directly — no mark-swap. Returns -1 iff no legal cell (full board;
// callers clamp before using it as an index).
fn greedy_move(q: Region, cells: Region, code: Int) -> Int {
  let mut best: Int = 0 - 1;
  let mut bestv: Int = 0;
  let mut picked: Int = 0;
  let mut j: Int = 0;
  while<9> j < 9 {
    let empty = match iget(cells, j) == 0 { true -> 1     false -> 0 };
    let v = iget(q, code * 9 + j);
    let gtr = match v > bestv { true -> 1     false -> 0 };
    let take = empty * (match picked == 0 { true -> 1     false -> gtr });
    mut best   with match take == 1 { true -> j     false -> best };
    mut bestv  with match take == 1 { true -> v     false -> bestv };
    mut picked with match empty == 1 { true -> 1     false -> picked };
    mut j with j + 1;
  }
  best
}

// The negamax target of an INTERNAL child `ccode`: `- max_{a in legal(ccode)}
// Q[ccode*9 + a]` (gamma = 1). Decodes `ccode` into `ncells` to find legal cells;
// the `max` seeds on the first legal cell so an all-negative row is respected.
fn negamax_target(q: Region, pow3: Region, ncells: Region, ccode: Int) -> Int {
  decode(ncells, pow3, ccode);
  let mut maxv: Int = 0;
  let mut picked: Int = 0;
  let mut j: Int = 0;
  while<9> j < 9 {
    let empty = match iget(ncells, j) == 0 { true -> 1     false -> 0 };
    let v = iget(q, ccode * 9 + j);
    let gtr = match v > maxv { true -> 1     false -> 0 };
    let take = empty * (match picked == 0 { true -> 1     false -> gtr });
    mut maxv   with match take == 1 { true -> v     false -> maxv };
    mut picked with match empty == 1 { true -> 1     false -> picked };
    mut j with j + 1;
  }
  0 - maxv
}

// ── One exploring-starts self-play game + the backward negamax update ──────────
// Play a self-play game from root `code0` with the first move FORCED to `forced_a`
// and GREEDY continuation to a terminal (no RNG — the deterministic schedule);
// record the trajectory in `traj` (4 lanes/ply: code, a, child, termcode where
// termcode 1=win / 0=draw / 2=internal); then update BACKWARD (terminal -> root)
// so each internal target reads freshly-updated child values. alpha = 1 => each
// update is a pure store `Q[code*9 + a] <- target`. The ONLY reward is the terminal
// game result (+1 win / 0 draw). `active = 0` makes the whole call a no-op (returns
// 0) — the caller's per-(s,a) gate, so no game is ever rooted at an illegal/terminal/
// occupied (s,a). Returns the ply count.
fn play_and_update(q: Region, pow3: Region, lines: Region, gcells: Region, ncells: Region, traj: Region, code0: Int, forced_a: Int, active: Int) -> Int {
  decode(gcells, pow3, code0);
  let mut code: Int = code0;
  let mut a: Int = forced_a;
  let mut done: Int = 1 - active;
  let mut nply: Int = 0;
  let mut ply: Int = 0;
  while<9> ply < 9 {
    let act = 1 - done;
    let m = to_move(gcells);
    let p = iget(pow3, a);
    let ccode = code + m * p;
    let old = iget(gcells, a);
    iput(gcells, a, match act == 1 { true -> m     false -> old });
    let win = has_line(gcells, lines, m);
    let full = match count_of(gcells, 0) == 0 { true -> 1     false -> 0 };
    let terminal = match win == 1 { true -> 1     false -> full };
    let termcode = match win == 1 { true -> 1     false -> match full == 1 { true -> 0     false -> 2 } };
    let base = ply * 4;
    iput(traj, base + 0, match act == 1 { true -> code     false -> iget(traj, base + 0) });
    iput(traj, base + 1, match act == 1 { true -> a        false -> iget(traj, base + 1) });
    iput(traj, base + 2, match act == 1 { true -> ccode    false -> iget(traj, base + 2) });
    iput(traj, base + 3, match act == 1 { true -> termcode false -> iget(traj, base + 3) });
    mut nply with nply + act;
    let internal = act * (1 - terminal);
    let safe_ccode = match internal == 1 { true -> ccode     false -> 0 };
    let g = greedy_move(q, gcells, safe_ccode);
    mut a    with match internal == 1 { true -> g         false -> a };
    mut code with match internal == 1 { true -> ccode     false -> code };
    mut done with match (act * terminal) == 1 { true -> 1  false -> done };
    mut ply with ply + 1;
  }
  let mut i: Int = nply - 1;
  while<9> i >= 0 {
    let base = i * 4;
    let rc = iget(traj, base + 0);
    let ra = iget(traj, base + 1);
    let rcc = iget(traj, base + 2);
    let tc = iget(traj, base + 3);
    let nt = negamax_target(q, pow3, ncells, rcc);
    let target = match tc == 2 { true -> nt     false -> tc };
    iput(q, rc * 9 + ra, target);
    mut i with i - 1;
  }
  nply
}

// One EXPLORING-STARTS sweep: every reachable non-terminal (state, move) pair is,
// once, the root of a self-play game, enumerated ascending (code, cell). The cell
// loop only runs for a legal non-terminal root (`alim = 9` iff root_ok, else 0);
// `empty` is the per-cell activation. Returns the ply count = update count for the
// sweep. The full training routine (5 of these) converges to perfect play.
fn train_sweep(q: Region, pow3: Region, lines: Region, cells: Region, gcells: Region, ncells: Region, traj: Region) -> Int {
  let mut plies: Int = 0;
  let mut code: Int = 0;
  while<19683> code < 19683 {
    decode(cells, pow3, code);
    let leg = is_legal(cells, lines);
    let nterm = match is_terminal(cells, lines) == 0 { true -> 1     false -> 0 };
    let root_ok = leg * nterm;
    let alim = match root_ok == 1 { true -> 9     false -> 0 };
    let mut a: Int = 0;
    while<9> a < alim {
      let empty = match iget(cells, a) == 0 { true -> 1     false -> 0 };
      let n = play_and_update(q, pow3, lines, gcells, ncells, traj, code, a, empty);
      mut plies with plies + n;
      mut a with a + 1;
    }
    mut code with code + 1;
  }
  plies
}
