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

fn put(r: Region, i: usize, v: Int) -> Unit = Floor::store::<Int>(Floor::handle_at(r, i * 8::usize), v)

fn lane(r: Region, i: usize) -> Int = Floor::load::<Int>(Floor::handle_at(r, i * 8::usize))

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
      rem with mut rem - p;
      d with mut d + 1;
    }
    put(cells, idx, d);
    j with mut j + 1::usize;
  }
}

// Count cells equal to `who` (0 = empty, 1 = X, 2 = O) over the decoded board.
fn count_of(cells: Region, who: Int) -> Int {
  let mut i: usize = 0::usize;
  let mut n: Int = 0;
  while<9> i < 9::usize {
    let v = lane(cells, i);
    n with mut match v == who { true -> n + 1     false -> n };
    i with mut i + 1::usize;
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
    found with mut match s == 3 { true -> 1     false -> found };
    l with mut l + 1::usize;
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
    found with mut match hit == 1 { true -> 1     false -> found };
    l with mut l + 1::usize;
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
      bo  with mut match better == 1 { true -> o     false -> bo };
      bd  with mut match better == 1 { true -> d     false -> bd };
      bk  with mut match better == 1 { true -> k2    false -> bk };
      bmv with mut match better == 1 { true -> ii    false -> bmv };
      i with mut i + 1::usize;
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
    code with mut code - 1;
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
    ldom with mut match xnt == 1 { true -> ldom + 1     false -> ldom };
    nwin with mut match win == 1 { true -> nwin + 1     false -> nwin };
    nblk with mut match block == 1 { true -> nblk + 1     false -> nblk };
    let setfirst = match member == 1 { true -> match firstc == (0 - 1) { true -> 1     false -> 0 }     false -> 0 };
    firstc with mut match setfirst == 1 { true -> i     false -> firstc };
    lastc with mut match member == 1 { true -> i     false -> lastc };
    i with mut i + 1;
  }
  put(results, 0::usize, ldom);
  put(results, 1::usize, nwin);
  put(results, 2::usize, nblk);
  put(results, 3::usize, nwin + nblk);
  put(results, 4::usize, firstc);
  put(results, 5::usize, lastc)
}
