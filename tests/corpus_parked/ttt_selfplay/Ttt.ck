// Ttt — impl: the tic-tac-toe SELF-PLAY Q-learning kernels. The board mechanics
// (`decode`/`count_of`/`has_line`/`to_move`/`is_legal`/`is_terminal`) and the
// retrograde `sweep` are the SAME pure-CkLang leaves as `tensor_ttt` (base-3 code
// in [0, 19683); no recursion, no `/`, no `%`, no float, no new intrinsic). Here
// the retrograde solver is the evaluation JUDGE ONLY — it produces `outc`/`best`
// used to GRADE the learned policy and to drive the perfect audit opponent; it
// NEVER feeds a Q-update. The learning kernels (`greedy_move`, `play_and_update`,
// `negamax_target`, `train_sweep`) learn 100% from terminal self-play outcomes and
// never reference `outc`/`best` — the oracle firewall (design.md §1).
//
// TRUTH IS Int {0,1}, NOT Bool (the bootstrap-codegen shape): every predicate
// returns Int 0/1 and combines with `*` (and) / `+`/compare (or), never `&&`/`||`
// inside a `while` in a user fn; `match` on a comparison scrutinee is the one
// branch form. `put`/`lane`/`iget`/`iput` are the cross-module memory doorway.

mod Ttt

fn put(r: Region, i: usize, v: Int) -> Unit = Floor::store::<Int>(Floor::address_at(r, i * 8::usize), v)

fn lane(r: Region, i: usize) -> Int = Floor::load::<Int>(Floor::address_at(r, i * 8::usize))

fn iget(r: Region, i: Int) -> Int = lane(r, i::usize)

fn iput(r: Region, i: Int, v: Int) -> Unit = put(r, i::usize, v)

fn bad(got: Int, want: Int, code: Int) -> Int {
  match got == want {
    true  -> 0
    false -> code
  }
}

fn first(sofar: Int, next: Int) -> Int {
  match sofar == 0 {
    true  -> next
    false -> sofar
  }
}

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

// ── Board decode + classification (read the decoded `cells` region) ────────────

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

// ── The retrograde sweep — the evaluation JUDGE (children settle before parents) ─
// Identical to `tensor_ttt::sweep`. Writes `outc`/`dist`/`best`. USED ONLY to grade
// the learned policy and to drive the perfect audit opponent — never in a Q-update.

fn sweep(pow3: Region, lines: Region, cells: Region, outc: Region, dist: Region, best: Region) -> Unit {
  let mut code: Int = 19682;
  while<19683> code >= 0 {
    decode(cells, pow3, code);
    let leg = is_legal(cells, lines);
    let m = to_move(cells);
    let opp = match m == 1 { true -> 2     false -> 1 };
    let oppline = has_line(cells, lines, opp);
    let nemp = count_of(cells, 0);
    let mut bo: Int = 0 - 2;
    let mut bd: Int = 0;
    let mut bk: Int = 0;
    let mut bmv: Int = 0 - 1;
    let mut i: usize = 0::usize;
    while<9> i < 9::usize {
      let empty = match lane(cells, i) == 0 { true -> 1     false -> 0 };
      let raw_child = code + m * lane(pow3, i);
      let safe_child = match empty == 1 { true -> raw_child     false -> 0 };
      let co = lane(outc, safe_child::usize);
      let cd = lane(dist, safe_child::usize);
      let o = 0 - co;
      let d = cd + 1;
      let k2 = (0 - o) * d;
      let keybetter = match o > bo { true -> 1     false -> match o == bo { true -> match k2 > bk { true -> 1     false -> 0 }     false -> 0 } };
      let better = empty * keybetter;
      let ii = i::Int;
      mut bo  with match better == 1 { true -> o     false -> bo };
      mut bd  with match better == 1 { true -> d     false -> bd };
      mut bk  with match better == 1 { true -> k2    false -> bk };
      mut bmv with match better == 1 { true -> ii    false -> bmv };
      mut i with i + 1::usize;
    }
    let so  = match oppline == 1 { true -> 0 - 1     false -> match nemp == 0 { true -> 0         false -> bo } };
    let sd  = match oppline == 1 { true -> 0         false -> match nemp == 0 { true -> 0         false -> bd } };
    let smv = match oppline == 1 { true -> 0 - 1     false -> match nemp == 0 { true -> 0 - 1     false -> bmv } };
    put(outc, code::usize, match leg == 1 { true -> so     false -> 0 });
    put(dist, code::usize, match leg == 1 { true -> sd     false -> 0 });
    put(best, code::usize, match leg == 1 { true -> smv    false -> 0 });
    mut code with code - 1;
  }
}

// ── The greedy policy (what the TUI will play) — argmax over LEGAL cells ────────
// `argmax_{a in legal} Q[code*9 + a]`, first-max-wins (strict `>`, ties -> lowest
// cell index). `code` is the state; `cells` its decoded board (for legality). The
// ONE reusable policy over a Q region — S3 lifts this verbatim. Returns -1 iff no
// legal cell (a full board; callers clamp before using it as an index).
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
// game result (+1 win / 0 draw); the JUDGE is never consulted. `active = 0` makes
// the whole call a no-op (returns 0) — the caller's per-(s,a) gate, so no game is
// ever rooted at an illegal/terminal/occupied (s,a). Returns the ply count.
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
// sweep. The full training routine (5 of these) is what S3 lifts to build the table.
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

// ── Evaluation vs the JUDGE (grading only) ─────────────────────────────────────
// Outcome-optimal count: for every reachable non-terminal state, the greedy move
// `a` is optimal iff `-outc[child(s,a)] == outc[s]`. Reads `outc` — the JUDGE — but
// never writes Q. Returns the count (4520 at convergence).
fn outcome_optimal_count(q: Region, pow3: Region, lines: Region, cells: Region, outc: Region) -> Int {
  let mut ok: Int = 0;
  let mut code: Int = 0;
  while<19683> code < 19683 {
    decode(cells, pow3, code);
    let leg = is_legal(cells, lines);
    let nterm = match is_terminal(cells, lines) == 0 { true -> 1     false -> 0 };
    let root_ok = leg * nterm;
    let m = to_move(cells);
    let g = greedy_move(q, cells, code);
    let safe_g = match root_ok == 1 { true -> g     false -> 0 };
    let child = code + m * iget(pow3, safe_g);
    let safe_child = match root_ok == 1 { true -> child     false -> 0 };
    let achieved = 0 - iget(outc, safe_child);
    let os = iget(outc, code);
    let good = match root_ok == 1 { true -> match achieved == os { true -> 1     false -> 0 }     false -> 0 };
    mut ok with ok + good;
    mut code with code + 1;
  }
  ok
}

// The reachable non-terminal state count (4520 — the agent plays BOTH sides).
fn reachable_states(pow3: Region, lines: Region, cells: Region) -> Int {
  let mut n: Int = 0;
  let mut code: Int = 0;
  while<19683> code < 19683 {
    decode(cells, pow3, code);
    let leg = is_legal(cells, lines);
    let nterm = match is_terminal(cells, lines) == 0 { true -> 1     false -> 0 };
    mut n with n + leg * nterm;
    mut code with code + 1;
  }
  n
}

// The reachable (s,a) domain size (16167) — legal non-terminal states x legal cells.
fn pair_domain(pow3: Region, lines: Region, cells: Region) -> Int {
  let mut total: Int = 0;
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
      mut total with total + empty;
      mut a with a + 1;
    }
    mut code with code + 1;
  }
  total
}

// Reachable (s,a) pairs whose Q is nonzero (the coverage proxy, 12994 — a genuine
// 0-draw target is indistinguishable from untouched, so this UNDERCOUNTS; the real
// convergence metric is `outcome_optimal_count`, which does not depend on it).
fn coverage_seen(q: Region, pow3: Region, lines: Region, cells: Region) -> Int {
  let mut seen: Int = 0;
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
      let nz = match iget(q, code * 9 + a) == 0 { true -> 0     false -> 1 };
      mut seen with seen + empty * nz;
      mut a with a + 1;
    }
    mut code with code + 1;
  }
  seen
}

// SP-6 value law: count Q entries NOT in {-1, 0, +1} over the first `n` words (0 at
// convergence — alpha = 1 keeps every written value the terminal-signed negamax
// value, and untouched entries are 0).
fn value_law_violations(q: Region, n: Int) -> Int {
  let mut bad: Int = 0;
  let mut i: Int = 0;
  while<200000> i < n {
    let v = iget(q, i);
    let ok = match v == 0 { true -> 1     false -> match v == 1 { true -> 1     false -> match v == (0 - 1) { true -> 1     false -> 0 } } };
    mut bad with match ok == 0 { true -> bad + 1     false -> bad };
    mut i with i + 1;
  }
  bad
}

// ── FNV-1a-64 fingerprints (the DV anchors) ────────────────────────────────────
// Offset basis 1469598103934665603, prime 1099511628211; `bxor` then `imul_mod`,
// the product modulo 2^64 — faithful to emulate.py's `fnv1a` (a negative word IS
// its 64-bit pattern).
fn fnv_region(r: Region, base: Int, n: Int) -> Int {
  let mut h: Int = 1469598103934665603;
  let mut i: Int = 0;
  while<200000> i < n {
    let hx = Floor::bxor::<Int>(h, iget(r, base + i));
    mut h with Floor::imul_mod::<Int>(hx, 1099511628211);
    mut i with i + 1;
  }
  h
}

// FNV-1a-64 over the REACHABLE-STATE rows only, in (code ascending, cell ascending)
// order — the same flatten as emulate.py's `q_touched_hash`. Stable across the
// untouched 0-sea. Converges to 4059275760441932967.
fn fnv_reachable(q: Region, pow3: Region, lines: Region, cells: Region) -> Int {
  let mut h: Int = 1469598103934665603;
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
      let v = iget(q, code * 9 + a);
      let hx = Floor::bxor::<Int>(h, v);
      let hnew = Floor::imul_mod::<Int>(hx, 1099511628211);
      mut h with match empty == 1 { true -> hnew     false -> h };
      mut a with a + 1;
    }
    mut code with code + 1;
  }
  h
}

// 0 iff the first `n` lanes of `a` and `b` are equal, else 1 (the DV witness).
fn regions_differ(a: Region, b: Region, n: Int) -> Int {
  let mut diff: Int = 0;
  let mut i: Int = 0;
  while<200000> i < n {
    mut diff with match iget(a, i) == iget(b, i) { true -> diff     false -> 1 };
    mut i with i + 1;
  }
  diff
}

// ── The whole-game audits (SP-2, SP-3) ─────────────────────────────────────────

// Play one game from `code0` to a terminal: the AGENT plays greedy(Q), the
// OPPONENT plays the JUDGE's perfect move `best[code]`. `agent_is_x = 1` => agent is
// X. Returns the result from X's view (+1 X wins / 0 draw / -1 O wins). `active = 0`
// => no-op returning 0. `best` is the JUDGE (audit opponent only, never a Q-update).
fn play_perfect(q: Region, best: Region, pow3: Region, lines: Region, gcells: Region, code0: Int, agent_is_x: Int, active: Int) -> Int {
  decode(gcells, pow3, code0);
  let mut code: Int = code0;
  let mut done: Int = 1 - active;
  let mut result: Int = 0;
  let mut ply: Int = 0;
  while<9> ply < 9 {
    let act = 1 - done;
    let m = to_move(gcells);
    let agent_to_move = match m == 1 { true -> agent_is_x     false -> 1 - agent_is_x };
    let gmove0 = greedy_move(q, gcells, code);
    let pmove = iget(best, code);
    let a0 = match agent_to_move == 1 { true -> gmove0     false -> pmove };
    let a = match a0 < 0 { true -> 0     false -> a0 };
    let old = iget(gcells, a);
    iput(gcells, a, match act == 1 { true -> m     false -> old });
    let win = has_line(gcells, lines, m);
    let full = match count_of(gcells, 0) == 0 { true -> 1     false -> 0 };
    let terminal = match win == 1 { true -> 1     false -> full };
    let xview = match m == 1 { true -> 1     false -> 0 - 1 };
    let res_this = match win == 1 { true -> xview     false -> 0 };
    let ccode = code + m * iget(pow3, a);
    mut result with match (act * terminal) == 1 { true -> res_this     false -> result };
    mut done   with match (act * terminal) == 1 { true -> 1            false -> done };
    mut code   with match (act * (1 - terminal)) == 1 { true -> ccode  false -> code };
    mut ply with ply + 1;
  }
  result
}

// Agent-to-move vs the perfect opponent from EVERY reachable state. Writes to
// `apres`: [0] realized == JUDGE-optimal count (4520), [1] AVOIDABLE losses (a loss
// from a not-already-lost state — must be 0), [2] forced losses (a loss where
// losing IS optimal, outc == -1 — 632).
fn audit_vs_perfect_allstates(q: Region, best: Region, pow3: Region, lines: Region, cells: Region, gcells: Region, outc: Region, apres: Region) -> Unit {
  let mut matches: Int = 0;
  let mut avoidable: Int = 0;
  let mut forced: Int = 0;
  let mut code: Int = 0;
  while<19683> code < 19683 {
    decode(cells, pow3, code);
    let leg = is_legal(cells, lines);
    let nterm = match is_terminal(cells, lines) == 0 { true -> 1     false -> 0 };
    let root_ok = leg * nterm;
    let agent_is_x = match to_move(cells) == 1 { true -> 1     false -> 0 };
    let xr = play_perfect(q, best, pow3, lines, gcells, code, agent_is_x, root_ok);
    let agent_res = match agent_is_x == 1 { true -> xr     false -> 0 - xr };
    let os = iget(outc, code);
    let good = match root_ok == 1 { true -> match agent_res == os { true -> 1     false -> 0 }     false -> 0 };
    let lost = match root_ok == 1 { true -> match agent_res < 0 { true -> 1     false -> 0 }     false -> 0 };
    let islost_state = match os == (0 - 1) { true -> 1     false -> 0 };
    mut matches   with matches + good;
    mut forced    with forced + lost * islost_state;
    mut avoidable with avoidable + lost * (1 - islost_state);
    mut code with code + 1;
  }
  iput(apres, 0, matches);
  iput(apres, 1, avoidable);
  iput(apres, 2, forced)
}

// ── The vs-RANDOM audit (SP-3) — the one LCG path (the systematic training uses no
// RNG). 64-bit MMIX/Knuth LCG, wraps mod 2^64 via two's-complement imul/iadd.
fn lcg_next(s: Int) -> Int {
  let m = Floor::imul::<Int>(s, 6364136223846793005);
  Floor::iadd::<Int>(m, 1442695040888963407)
}

// `x mod k` for x in [0, 2^31) and k in [1, 9], division-free: a Horner remainder
// over the 31 bits (rem = rem*2 + bit, reduced by one bounded subtraction). Mirrors
// emulate.py's `bounded_mod` (the `floor urem` a compiled kernel would use).
fn mod_small(x: Int, k: Int) -> Int {
  let mut rem: Int = 0;
  let mut b: Int = 30;
  while<31> b >= 0 {
    let bit = Floor::band::<Int>(Floor::sshr::<Int>(x, b), 1);
    mut rem with (rem + rem) + bit;
    mut rem with match rem >= k { true -> rem - k     false -> rem };
    mut b with b - 1;
  }
  rem
}

// The `idx`-th empty cell of `cells` (0-based, ascending) — emulate.py's `lc[idx]`.
fn nth_empty(cells: Region, idx: Int) -> Int {
  let mut seen: Int = 0;
  let mut res: Int = 0;
  let mut j: Int = 0;
  while<9> j < 9 {
    let empty = match iget(cells, j) == 0 { true -> 1     false -> 0 };
    let hit = empty * (match seen == idx { true -> 1     false -> 0 });
    mut res  with match hit == 1 { true -> j     false -> res };
    mut seen with seen + empty;
    mut j with j + 1;
  }
  res
}

// 20000 alternating-side games (agent greedy(Q) vs an LCG-random opponent, seed
// 0xB16B00B5). The LCG advances ONCE per RANDOM move (never on the agent's greedy
// move) — the exact draw stream emulate.py consumes. `idx = ((state >> 33) mod k)`;
// the unsigned `>> 33` is the arithmetic shift masked to 31 bits (identical low
// bits, no signed reinterpret needed). Writes to `rres`: [0] wins, [1] draws,
// [2] losses (0 — the agent never loses).
fn audit_vs_random(q: Region, pow3: Region, lines: Region, gcells: Region, rres: Region) -> Unit {
  let mut wins: Int = 0;
  let mut draws: Int = 0;
  let mut losses: Int = 0;
  let mut rng: Int = 2976579765;
  let mut i: Int = 0;
  while<20000> i < 20000 {
    let agent_is_x = match Floor::band::<Int>(i, 1) == 0 { true -> 1     false -> 0 };
    decode(gcells, pow3, 0);
    let mut code: Int = 0;
    let mut done: Int = 0;
    let mut xview: Int = 0;
    let mut ply: Int = 0;
    while<9> ply < 9 {
      let act = 1 - done;
      let m = to_move(gcells);
      let agent_to_move = match m == 1 { true -> agent_is_x     false -> 1 - agent_is_x };
      let random_now = act * (1 - agent_to_move);
      mut rng with match random_now == 1 { true -> lcg_next(rng)     false -> rng };
      let gmove0 = greedy_move(q, gcells, code);
      let gmove = match gmove0 < 0 { true -> 0     false -> gmove0 };
      let k = count_of(gcells, 0);
      let idxraw = Floor::band::<Int>(Floor::sshr::<Int>(rng, 33), 2147483647);
      let idx = mod_small(idxraw, k);
      let rmove = nth_empty(gcells, idx);
      let a = match agent_to_move == 1 { true -> gmove     false -> rmove };
      let old = iget(gcells, a);
      iput(gcells, a, match act == 1 { true -> m     false -> old });
      let win = has_line(gcells, lines, m);
      let full = match count_of(gcells, 0) == 0 { true -> 1     false -> 0 };
      let terminal = match win == 1 { true -> 1     false -> full };
      let xv = match m == 1 { true -> 1     false -> 0 - 1 };
      let res_this = match win == 1 { true -> xv     false -> 0 };
      let ccode = code + m * iget(pow3, a);
      mut xview with match (act * terminal) == 1 { true -> res_this     false -> xview };
      mut done  with match (act * terminal) == 1 { true -> 1            false -> done };
      mut code  with match (act * (1 - terminal)) == 1 { true -> ccode  false -> code };
      mut ply with ply + 1;
    }
    let res = match agent_is_x == 1 { true -> xview     false -> 0 - xview };
    mut wins   with match res > 0 { true -> wins + 1     false -> wins };
    mut losses with match res < 0 { true -> losses + 1   false -> losses };
    mut draws  with match res == 0 { true -> draws + 1    false -> draws };
    mut i with i + 1;
  }
  iput(rres, 0, wins);
  iput(rres, 1, draws);
  iput(rres, 2, losses)
}
