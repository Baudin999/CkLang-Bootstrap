// Ttt — impl: the tic-tac-toe DATA-GENERATION kernels. Public surface + the
// encoding / retrograde / dataset prose in Ttt.ckh. Nothing here is special: a
// board is a base-3 integer, the sweep is one descending `while<19683>` over the
// closed code space, and every op is a `Floor::load`/`store` leaf, a scalar
// compare/add/mul, or a bounded loop. NO recursion, NO `/`, NO `%`, NO float, NO
// new intrinsic, NO floor change. `put`/`lane` are the cross-module memory doorway
// (the per-module memory wall — plan_training.md §6.5); one law, two call sites
// (Main + Probes).
//
// TRUTH IS Int {0,1}, NOT Bool (the bootstrap-codegen shape). A `-> Bool` user fn
// whose truth value is carried across a loop does not lower under the current
// Cranelift path (its verifier rejects the sub-word return threaded through the
// loop's block params); an `Int` accumulator through the same loop lowers cleanly
// (the `count_of` precedent). So every predicate here returns Int 0/1 and combines
// with `*` (and), `+`/compare (or), never the value-logical `&&`/`||` — which the
// bootstrap also refuses to lower inside a `while` in a user fn. `match` on a
// comparison scrutinee (the `count_of`/`argmax_row` idiom) is the one branch form.

mod Ttt

fn put(r: Region, i: usize, v: Int) -> Unit = Floor::store::<Int>(Floor::address_at(r, i * 8::usize), v)

fn lane(r: Region, i: usize) -> Int = Floor::load::<Int>(Floor::address_at(r, i * 8::usize))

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

// The base-3 place values 3^0 .. 3^8. `decode` subtracts against these to peel
// digits (no `/`, no `%`); `sweep` adds `m * pow3[i]` to reach a child board.
fn fill_pow3(pow3: Region) -> Unit {
  put(pow3, 0::usize, 1);   put(pow3, 1::usize, 3);    put(pow3, 2::usize, 9);
  put(pow3, 3::usize, 27);  put(pow3, 4::usize, 81);   put(pow3, 5::usize, 243);
  put(pow3, 6::usize, 729); put(pow3, 7::usize, 2187); put(pow3, 8::usize, 6561)
}

// The 8 winning lines as 24 lanes (3 cell indices each): rows, columns, diagonals.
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

// Peel `code` into 9 base-3 digits high-to-low: at each place `idx` subtract
// `pow3[idx]` while it fits (at most twice — the invariant `rem < 3·pow3[idx]`
// holds descending), leaving the digit. Pure subtraction — NO `/`, NO `%`.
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

// Count cells equal to `who` (0 = empty, 1 = X, 2 = O) over the decoded board.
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

// 1 iff `who` fully occupies some winning line, else 0.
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

// 1 iff some line holds exactly two `who` marks and one empty cell — `who` can
// complete it in one move (an immediate win for X, or an O threat), else 0.
fn two_empty(cells: Region, lines: Region, who: Int) -> Int {
  let mut l: usize = 0::usize;
  let mut found: Int = 0;
  while<8> l < 8::usize {
    let a = lane(lines, l * 3::usize);
    let b = lane(lines, l * 3::usize + 1::usize);
    let c = lane(lines, l * 3::usize + 2::usize);
    let va = lane(cells, a::usize);
    let vb = lane(cells, b::usize);
    let vc = lane(cells, c::usize);
    let nwho = ((match va == who { true -> 1     false -> 0 })
              + (match vb == who { true -> 1     false -> 0 }))
              + (match vc == who { true -> 1     false -> 0 });
    let nemp = ((match va == 0 { true -> 1     false -> 0 })
              + (match vb == 0 { true -> 1     false -> 0 }))
              + (match vc == 0 { true -> 1     false -> 0 });
    let hit = match nwho == 2 { true -> match nemp == 1 { true -> 1     false -> 0 }     false -> 0 };
    mut found with match hit == 1 { true -> 1     false -> found };
    mut l with l + 1::usize;
  }
  found
}

// Whose move: 1 (X) when #X == #O, 2 (O) when #X == #O + 1, else 0 (illegal parity).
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

// 1 iff the board is reachable in a real game, else 0: valid parity, not both
// players lined, and any line belongs to the player who just moved. The four
// illegality clauses are summed as Int flags (`*`/`+` for the and/or the
// value-logical operators would otherwise spell).
fn is_legal(cells: Region, lines: Region) -> Int {
  let m = to_move(cells);
  let xl = has_line(cells, lines, 1);
  let ol = has_line(cells, lines, 2);
  let bad0 = match m == 0 { true -> 1     false -> 0 };                                          // illegal parity
  let bad1 = match xl == 1 { true -> ol     false -> 0 };                                        // both lined (xl AND ol)
  let bad2 = match xl == 1 { true -> match m != 2 { true -> 1     false -> 0 }     false -> 0 }; // X lined but not O's turn
  let bad3 = match ol == 1 { true -> match m != 1 { true -> 1     false -> 0 }     false -> 0 }; // O lined but not X's turn
  let anybad = (bad0 + bad1) + (bad2 + bad3);
  match anybad == 0 { true -> 1     false -> 0 }
}

// 1 iff the game is over (either player lined, or the board is full), else 0.
fn is_terminal(cells: Region, lines: Region) -> Int {
  let xl = has_line(cells, lines, 1);
  let ol = has_line(cells, lines, 2);
  let full = match count_of(cells, 0) == 0 { true -> 1     false -> 0 };
  match ((xl + ol) + full) == 0 { true -> 0     false -> 1 }
}

// ── The retrograde sweep (one descending pass; children settle before parents) ─

fn sweep(pow3: Region, lines: Region, cells: Region, outc: Region, dist: Region, best: Region) -> Unit {
  let mut code: Int = 19682;
  while<19683> code >= 0 {
    decode(cells, pow3, code);
    let leg = is_legal(cells, lines);
    let m = to_move(cells);
    let opp = match m == 1 { true -> 2     false -> 1 };
    let oppline = has_line(cells, lines, opp);
    let nemp = count_of(cells, 0);

    // Best over empty cells i, maximising the key (outcome, −outcome·dist) with a
    // STRICT `>` (ties keep the earlier, i.e. lowest, cell index). `bo` seeds at −2
    // so the first empty cell always wins. A non-empty cell reads a dummy child
    // (index 0) that the `empty` gate zeroes out — never contributing.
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
      // key (o, k2) strictly greater than the running best (o, bk)?
      let keybetter = match o > bo { true -> 1     false -> match o == bo { true -> match k2 > bk { true -> 1     false -> 0 }     false -> 0 } };
      let better = empty * keybetter;
      let ii = i::Int;
      mut bo  with match better == 1 { true -> o     false -> bo };
      mut bd  with match better == 1 { true -> d     false -> bd };
      mut bk  with match better == 1 { true -> k2    false -> bk };
      mut bmv with match better == 1 { true -> ii    false -> bmv };
      mut i with i + 1::usize;
    }

    // Settle: terminal loss (opponent lined) → (−1, 0, −1); full-board draw →
    // (0, 0, −1); else the depth-aware best move. Illegal codes store 0 (never read
    // as a child — a legal node's children are always legal).
    let so  = match oppline == 1 { true -> 0 - 1     false -> match nemp == 0 { true -> 0         false -> bo } };
    let sd  = match oppline == 1 { true -> 0         false -> match nemp == 0 { true -> 0         false -> bd } };
    let smv = match oppline == 1 { true -> 0 - 1     false -> match nemp == 0 { true -> 0 - 1     false -> bmv } };
    put(outc, code::usize, match leg == 1 { true -> so     false -> 0 });
    put(dist, code::usize, match leg == 1 { true -> sd     false -> 0 });
    put(best, code::usize, match leg == 1 { true -> smv    false -> 0 });
    mut code with code - 1;
  }
}

// ── The tactical dataset census (ascending enumeration; pure line geometry) ────

fn count_dataset(pow3: Region, lines: Region, cells: Region, results: Region) -> Unit {
  let mut i: Int = 0;
  let mut ldom: Int = 0;
  let mut nwin: Int = 0;
  let mut nblk: Int = 0;
  let mut firstc: Int = 0 - 1;
  let mut lastc: Int = 0 - 1;
  while<19683> i < 19683 {
    decode(cells, pow3, i);
    let leg = is_legal(cells, lines);
    let mv1 = match to_move(cells) == 1 { true -> 1     false -> 0 };
    let nterm = match is_terminal(cells, lines) == 0 { true -> 1     false -> 0 };
    let xnt = (leg * mv1) * nterm;                        // legal X-to-move non-terminal
    let xwin = two_empty(cells, lines, 1);               // X has an immediate win
    let othreat = two_empty(cells, lines, 2);            // O threatens
    let notwin = match xwin == 0 { true -> 1     false -> 0 };
    let win = xnt * xwin;
    let block = (xnt * notwin) * othreat;
    let member = win + block;                            // mutually exclusive ⇒ 0 or 1
    mut ldom with match xnt == 1 { true -> ldom + 1     false -> ldom };
    mut nwin with match win == 1 { true -> nwin + 1     false -> nwin };
    mut nblk with match block == 1 { true -> nblk + 1     false -> nblk };
    let setfirst = match member == 1 { true -> match firstc == (0 - 1) { true -> 1     false -> 0 }     false -> 0 };
    mut firstc with match setfirst == 1 { true -> i     false -> firstc };
    mut lastc with match member == 1 { true -> i     false -> lastc };
    mut i with i + 1;
  }
  put(results, 0::usize, ldom);
  put(results, 1::usize, nwin);
  put(results, 2::usize, nblk);
  put(results, 3::usize, nwin + nblk);
  put(results, 4::usize, firstc);
  put(results, 5::usize, lastc)
}

// ── Int-indexed region doorway (training uses Int cursors throughout) ──────────
// The classifiers above index cells with `usize` counters; the training kernels
// carry Int cursors (base = e·59, class·48+unit, …) and convert once at the
// region boundary. `iget`/`iput` are that one conversion — never a second `put`.
fn iget(r: Region, i: Int) -> Int = lane(r, i::usize)

fn iput(r: Region, i: Int, v: Int) -> Unit = put(r, i::usize, v)

// ── The FROZEN conjunction-detector layer (48 units; the XOR-licensed ReLU block)
// The 48 units in emulate.py's UNITS order: for each of the 8 lines (a,b,c), for
// each target t ∈ {a,b,c}, for each player p ∈ {1,2} — `k = l·6 + ti·2 + (p−1)`.
// `units[k·4 .. k·4+3] = (t, u, v, p)` where (u,v) are the line's OTHER two cells
// in original order. This order is load-bearing: k=22 = (6,0,3,X), k=23 = (6,0,3,O),
// k=46 = (6,2,4,X) — the units the first three hand steps fire (tables.md §B).
fn fill_units(lines: Region, units: Region) -> Unit {
  let mut l: Int = 0;
  while<8> l < 8 {
    let a = iget(lines, l * 3 + 0);
    let b = iget(lines, l * 3 + 1);
    let c = iget(lines, l * 3 + 2);
    let mut ti: Int = 0;
    while<3> ti < 3 {
      let t = iget(lines, l * 3 + ti);
      let u = match ti == 0 { true -> b     false -> a };   // ti=0→(b,c); ti=1→(a,c); ti=2→(a,b)
      let v = match ti == 2 { true -> b     false -> c };
      let mut p: Int = 1;
      while<2> p <= 2 {
        let k = (l * 6 + ti * 2) + (p - 1);
        iput(units, k * 4 + 0, t);
        iput(units, k * 4 + 1, u);
        iput(units, k * 4 + 2, v);
        iput(units, k * 4 + 3, p);
        mut p with p + 1;
      }
      mut ti with ti + 1;
    }
    mut l with l + 1;
  }
}

// Write the 48-unit hidden vector for the board in `cells` to `dst[dbase .. dbase+47]`.
// `unit(t,u,v,p) = relu([cell u==p] + [cell v==p] + [cell t==0] − 2)` fires (=1) iff
// cells u,v hold p and target t is empty — for three binary features that is exactly
// the AND `hu·hv·ht`. Pure conjunction, no weights trained (the frozen block).
fn hidden_into(cells: Region, units: Region, dst: Region, dbase: Int) -> Unit {
  let mut k: Int = 0;
  while<48> k < 48 {
    let t = iget(units, k * 4 + 0);
    let u = iget(units, k * 4 + 1);
    let v = iget(units, k * 4 + 2);
    let p = iget(units, k * 4 + 3);
    let hu = match iget(cells, u) == p { true -> 1     false -> 0 };
    let hv = match iget(cells, v) == p { true -> 1     false -> 0 };
    let ht = match iget(cells, t) == 0 { true -> 1     false -> 0 };
    iput(dst, dbase + k, (hu * hv) * ht);
    mut k with k + 1;
  }
}

// ── The example table — one record per tactical state, ascending code order ────
// Record stride 59 lanes at base = e·59: [0] code, [1] label y (= best_move), [2..11]
// the 9 cells (for legal-cell detection), [11..59] the 48 frozen hidden features.
// Enumerate ALL codes ascending; the membership test is the SAME line geometry as
// `count_dataset`. Non-members write into the current (not-yet-committed) slot e and
// are overwritten by the next member — e only advances on a member, so committed
// records are exactly the 2010 tactical states. Returns the dataset size.
fn build_examples(pow3: Region, lines: Region, units: Region, cells: Region, best: Region, ex: Region) -> Int {
  let mut i: Int = 0;
  let mut e: Int = 0;
  while<19683> i < 19683 {
    decode(cells, pow3, i);
    let leg = is_legal(cells, lines);
    let mv1 = match to_move(cells) == 1 { true -> 1     false -> 0 };
    let nterm = match is_terminal(cells, lines) == 0 { true -> 1     false -> 0 };
    let xnt = (leg * mv1) * nterm;
    let xwin = two_empty(cells, lines, 1);
    let othreat = two_empty(cells, lines, 2);
    let notwin = match xwin == 0 { true -> 1     false -> 0 };
    let win = xnt * xwin;
    let block = (xnt * notwin) * othreat;
    let member = win + block;
    let base = e * 59;
    iput(ex, base + 0, i);
    iput(ex, base + 1, iget(best, i));
    let mut j: Int = 0;
    while<9> j < 9 {
      iput(ex, (base + 2) + j, iget(cells, j));
      mut j with j + 1;
    }
    hidden_into(cells, units, ex, base + 11);
    mut e with e + match member == 1 { true -> 1     false -> 0 };
    mut i with i + 1;
  }
  e
}

// ── The multi-class margin head (9 classes × 48 units), trained by margin descent ─

// Scores `z[c] = Σ_k Wh[c·48+k] · h[k]` for the example at `base` (`S = 1`, no rescale).
fn scores_into(ex: Region, base: Int, wh: Region, z: Region) -> Unit {
  let mut c: Int = 0;
  while<9> c < 9 {
    let mut s: Int = 0;
    let mut k: Int = 0;
    while<48> k < 48 {
      mut s with s + iget(wh, c * 48 + k) * iget(ex, (base + 11) + k);
      mut k with k + 1;
    }
    iput(z, c, s);
    mut c with c + 1;
  }
}

// The margin subgradient `dz` (reset in place): for each LEGAL competitor cell j ≠ y
// whose margin `δ − (z_y − z_j) > 0` is violated (δ = 1), `dz[y] −= 1; dz[j] += 1`.
// Σ dz = 0 by construction (the weight-sum invariant TTT-6 rides on this).
fn margin_grad_into(ex: Region, base: Int, y: Int, z: Region, dz: Region) -> Unit {
  let mut c: Int = 0;
  while<9> c < 9 { iput(dz, c, 0); mut c with c + 1; }
  let zy = iget(z, y);
  let mut j: Int = 0;
  while<9> j < 9 {
    let empty = match iget(ex, (base + 2) + j) == 0 { true -> 1     false -> 0 };
    let notY  = match j == y { true -> 0     false -> 1 };
    let viol  = match (1 - (zy - iget(z, j))) > 0 { true -> 1     false -> 0 };
    let hit   = (empty * notY) * viol;
    iput(dz, y, iget(dz, y) - hit);
    iput(dz, j, iget(dz, j) + hit);
    mut j with j + 1;
  }
}

// One online pass over examples `0 .. lim` (lim = 0 ⇒ a no-op, the converged epoch):
// per example, `z = Wh·h`, `dz = margin_grad`, then `Wh[c·48+k] −= dz[c]·h[k]`
// (`lr_shift = 0` ⇒ the update IS the unit-integer gradient; h ∈ {0,1} so only firing
// units move, exactly emulate.py's guarded `if dz[c]: if h[k]:` loop).
fn update_pass(ex: Region, lim: Int, wh: Region, z: Region, dz: Region) -> Unit {
  let mut e: Int = 0;
  while<2010> e < lim {
    let base = e * 59;
    let y = iget(ex, base + 1);
    scores_into(ex, base, wh, z);
    margin_grad_into(ex, base, y, z, dz);
    let mut c: Int = 0;
    while<9> c < 9 {
      let dzc = iget(dz, c);
      let mut k: Int = 0;
      while<48> k < 48 {
        let idx = c * 48 + k;
        iput(wh, idx, iget(wh, idx) - dzc * iget(ex, (base + 11) + k));
        mut k with k + 1;
      }
      mut c with c + 1;
    }
    mut e with e + 1;
  }
}

// Total margin loss over all `nex` examples at the current weights: Σ over legal
// competitors j ≠ y of `max(0, δ − (z_y − z_j))`. With `Wh = 0` every margin is 1, so
// this is Σ(|legal| − 1) = 4792 (the epoch-0 closed form, TTT-3).
fn total_loss(ex: Region, nex: Int, wh: Region, z: Region) -> Int {
  let mut e: Int = 0;
  let mut ltot: Int = 0;
  while<2010> e < nex {
    let base = e * 59;
    let y = iget(ex, base + 1);
    scores_into(ex, base, wh, z);
    let zy = iget(z, y);
    let mut j: Int = 0;
    while<9> j < 9 {
      let empty = match iget(ex, (base + 2) + j) == 0 { true -> 1     false -> 0 };
      let notY  = match j == y { true -> 0     false -> 1 };
      let m = 1 - (zy - iget(z, j));
      let add = match (empty * notY) == 1 { true -> match m > 0 { true -> m     false -> 0 }     false -> 0 };
      mut ltot with ltot + add;
      mut j with j + 1;
    }
    mut e with e + 1;
  }
  ltot
}

// The online training loop: at the top of each epoch record loss + weight-sum +
// weight-hash, stop the instant loss hits 0 (setting the epoch cursor past the bound
// is the break), else run one online pass. Records exactly conv+1 checkpoint words in
// `losses`/`sums`/`hashes`. Returns the converging epoch (17 by the closed form).
fn train(ex: Region, nex: Int, wh: Region, losses: Region, sums: Region, hashes: Region, z: Region, dz: Region) -> Int {
  let mut ep: Int = 0;
  let mut conv: Int = 0 - 1;
  while<64> ep < 64 {
    let ltot = total_loss(ex, nex, wh, z);
    iput(losses, ep, ltot);
    iput(sums, ep, wsum(wh));
    iput(hashes, ep, whash(wh));
    let converged = match ltot == 0 { true -> 1     false -> 0 };
    mut conv with match converged == 1 { true -> ep     false -> conv };
    let lim = match converged == 1 { true -> 0     false -> nex };
    update_pass(ex, lim, wh, z, dz);
    mut ep with match converged == 1 { true -> 64     false -> ep + 1 };
  }
  conv
}

// Policy exactness (TTT-5): argmax over LEGAL cells (first-max-wins, strict `>`, ties →
// lowest index — the SAME rule as the perfect-play label and `argmax_row`). `best`
// carries a valid index at all times (seeded 0, committed on the first legal cell) so
// `z[best]` is never an out-of-range read. Returns the count matching the label.
fn policy_correct(ex: Region, nex: Int, wh: Region, z: Region) -> Int {
  let mut e: Int = 0;
  let mut ok: Int = 0;
  while<2010> e < nex {
    let base = e * 59;
    let y = iget(ex, base + 1);
    scores_into(ex, base, wh, z);
    let mut best: Int = 0;
    let mut picked: Int = 0;
    let mut j: Int = 0;
    while<9> j < 9 {
      let empty = match iget(ex, (base + 2) + j) == 0 { true -> 1     false -> 0 };
      let gtr = match iget(z, j) > iget(z, best) { true -> 1     false -> 0 };
      let take = empty * (match picked == 0 { true -> 1     false -> gtr });
      mut best   with match take == 1 { true -> j     false -> best };
      mut picked with match empty == 1 { true -> 1     false -> picked };
      mut j with j + 1;
    }
    mut ok with match best == y { true -> ok + 1     false -> ok };
    mut e with e + 1;
  }
  ok
}

// ── Weight fingerprints (the checkpoint anchors) ───────────────────────────────
// Σ Wh over the 432 head weights — the balanced-update invariant is `wsum ≡ 0`.
fn wsum(wh: Region) -> Int {
  let mut i: Int = 0;
  let mut s: Int = 0;
  while<432> i < 432 {
    mut s with s + iget(wh, i);
    mut i with i + 1;
  }
  s
}

// FNV-1a-64 over `n` Int lanes of `r` from `base`, mirroring emulate.py's `fnv1a`
// EXACTLY: offset basis 1469598103934665603, prime 1099511628211; `h ^= v` then
// `h *= prime`. `bxor` is the raw 64-bit xor and `imul_mod` the product modulo 2^64
// (== `& MASK64`; `*` would refuse the overflow, V5); a negative weight IS its
// 64-bit pattern, so no explicit masking.
fn fnv_region(r: Region, base: Int, n: Int) -> Int {
  let mut h: Int = 1469598103934665603;
  let mut i: Int = 0;
  while<432> i < n {
    let hx = Floor::bxor::<Int>(h, iget(r, base + i));
    mut h with Floor::imul_mod::<Int>(hx, 1099511628211);
    mut i with i + 1;
  }
  h
}

// The head-weight hash: FNV-1a over the 432 weights in row-major (class-major) order —
// the SAME flatten as emulate.py's `w_hash`. The final value is 12898097497737624469.
fn whash(wh: Region) -> Int = fnv_region(wh, 0, 432)

// 1 iff any of the first `n` lanes of `r` is non-zero, else 0 (the `Σ Wh ≡ 0`
// checkpoint witness, TTT-6 — every per-epoch weight-sum must be exactly 0).
fn nonzero_in(r: Region, n: Int) -> Int {
  let mut i: Int = 0;
  let mut nz: Int = 0;
  while<64> i < n {
    mut nz with match iget(r, i) == 0 { true -> nz     false -> 1 };
    mut i with i + 1;
  }
  nz
}

// 0 iff the first `n` lanes of `a` and `b` are equal, else 1 (the determinism witness).
fn regions_differ(a: Region, b: Region, n: Int) -> Int {
  let mut i: Int = 0;
  let mut diff: Int = 0;
  while<432> i < n {
    mut diff with match iget(a, i) == iget(b, i) { true -> diff     false -> 1 };
    mut i with i + 1;
  }
  diff
}
