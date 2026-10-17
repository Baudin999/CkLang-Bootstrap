// Tul — impl: the tic-tac-toe EXACT-UNLEARNING kernels (capability C3, the
// ttt_unlearn stone). It REUSES the landed tensor_ttt data-generation + training
// kernels VERBATIM (a corpus app compiles only its own dir + stdlib, so the
// tensor_ttt `Ttt` module is not reachable across the app boundary — the kernels
// are COPIED, not cross-referenced; shrink-only, nothing new on the floor) and
// ADDS the unlearning pieces: the human-readable GAME walk (`game_codes`), the
// shortened-dataset builder (`filter_examples`), the fixed-pass trainer with a
// step-checkpoint snapshot and a resume gate (`train_fixed` / `snapshot_if`), and
// the influence-delta witnesses (`wdiff_into` / `count_nonzero` / `abs_sum`). The
// checkpoint/resume/bit-equality prose lives in Tul.ckh. NO recursion, NO `/`, NO
// `%`, NO float, NO new intrinsic, NO floor change.
//
// TWO MANDATORY LOWERING IDIOMS (the tensor_ttt header law, inherited here):
//   (1) predicates return Int {0,1}, NEVER Bool across a loop (a `-> Bool` value
//       threaded through a `while` does not lower under the bootstrap codegen);
//   (2) no `&&`/`||` inside a `while` in a user fn — combine flags with `*` (and)
//       and `+`/compare (or). `match` on a comparison scrutinee is the branch form.
// The per-module memory wall: `put`/`lane`/`iget`/`iput` are the cross-module
// doorway that keeps the kernels `test fn`-reachable (a direct `Floor::load` in the
// test module walls). One law, two call sites (Main + Probes).

mod Tul

fn put(r: Region, i: usize, v: Int) -> Unit = Floor::store::<Int>(Floor::address_at(r, i * 8::usize), v)

fn lane(r: Region, i: usize) -> Int = Floor::load::<Int>(Floor::address_at(r, i * 8::usize))

fn bad(got: Int, want: Int, code: Int) -> Int {
  match got == want {
    true  -> 0
    false -> code
  }
}

// The NON-VACUITY atom: 0 when `a` and `b` DIFFER (the removal genuinely changed
// the head), else the failure `code` — the mirror of `bad`.
fn bad_ne(a: Int, b: Int, code: Int) -> Int {
  match a != b {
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

// ── Int-indexed region doorway ─────────────────────────────────────────────────
fn iget(r: Region, i: Int) -> Int = lane(r, i::usize)
fn iput(r: Region, i: Int, v: Int) -> Unit = put(r, i::usize, v)

// ── The constant tables ───────────────────────────────────────────────────────

// The base-3 place values 3^0 .. 3^8. `decode` subtracts against these to peel
// digits (no `/`, no `%`); `encode` and `sweep` add `m * pow3[i]` to reach a child.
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

// Seed the removed game's move list `[1,7,3,8,6,0,4,2,5]` (cells 0..8 row-major,
// X first) — the human-readable playthrough whose visited X-to-move tactical states
// are the removal set (design_t4.md §C3.1).
fn fill_game(game: Region) -> Unit {
  put(game, 0::usize, 1);  put(game, 1::usize, 7);  put(game, 2::usize, 3);
  put(game, 3::usize, 8);  put(game, 4::usize, 6);  put(game, 5::usize, 0);
  put(game, 6::usize, 4);  put(game, 7::usize, 2);  put(game, 8::usize, 5)
}

// ── Board decode/encode + classification ───────────────────────────────────────

// Peel `code` into 9 base-3 digits high-to-low by pure subtraction — NO `/`, NO `%`.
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

// Encode the 9-cell board back to its base-3 code — `Σ cells[i]·pow3[i]`.
fn encode(cells: Region, pow3: Region) -> Int {
  let mut i: Int = 0;
  let mut code: Int = 0;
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

// ── The FROZEN conjunction-detector layer (48 units) ───────────────────────────
fn fill_units(lines: Region, units: Region) -> Unit {
  let mut l: Int = 0;
  while<8> l < 8 {
    let a = iget(lines, l * 3 + 0);
    let b = iget(lines, l * 3 + 1);
    let c = iget(lines, l * 3 + 2);
    let mut ti: Int = 0;
    while<3> ti < 3 {
      let t = iget(lines, l * 3 + ti);
      let u = match ti == 0 { true -> b     false -> a };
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
// Record stride 59 at base = e·59: [0] code, [1] label, [2..11] cells, [11..59]
// the 48 frozen features. Membership = the same tactical geometry (X immediate win
// OR O threat with no X win). Returns the dataset size (2010).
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

// ── The GAME walk — the visited X-to-move tactical states (the removal set) ─────
// Walk the move list, and at each state BEFORE placing a move record the code IFF
// X-to-move, non-terminal, and tactical (an X immediate win OR an O threat) — the
// SAME membership as `build_examples`. Writes the tactical codes ascending into
// `out` (ply order = ascending: 17526, 18257, 18356) and returns the count (3).
fn game_codes(pow3: Region, lines: Region, gb: Region, game: Region, out: Region) -> Int {
  let mut z: Int = 0;
  while<9> z < 9 { iput(gb, z, 0); mut z with z + 1; }
  let mut ply: Int = 0;
  let mut n: Int = 0;
  while<9> ply < 9 {
    let mv1 = match to_move(gb) == 1 { true -> 1     false -> 0 };
    let nterm = match is_terminal(gb, lines) == 0 { true -> 1     false -> 0 };
    let xwin = two_empty(gb, lines, 1);
    let othreat = two_empty(gb, lines, 2);
    let member = match (xwin + othreat) > 0 { true -> 1     false -> 0 };
    let tac = (mv1 * nterm) * member;
    let code = encode(gb, pow3);
    iput(out, n, match tac == 1 { true -> code     false -> iget(out, n) });
    mut n with n + tac;
    let who = match mv1 == 1 { true -> 1     false -> 2 };
    let cell = iget(game, ply);
    iput(gb, cell, who);
    mut ply with ply + 1;
  }
  n
}

// ── The shortened dataset — drop the 3 removed codes, order preserved ──────────
// Copy every record of `ex` (2010) into `out` EXCEPT the three removed codes; the
// destination cursor advances only on a kept record (a removed record writes into
// the not-yet-committed slot and is overwritten — the `build_examples` idiom).
// Returns the shortened size (2007).
fn filter_examples(ex: Region, nex: Int, out: Region, c0: Int, c1: Int, c2: Int) -> Int {
  let mut i: Int = 0;
  let mut s: Int = 0;
  while<2010> i < nex {
    let sbase = i * 59;
    let code = iget(ex, sbase);
    let removed = match code == c0 { true -> 1     false -> match code == c1 { true -> 1     false -> match code == c2 { true -> 1     false -> 0 } } };
    let keep = match removed == 1 { true -> 0     false -> 1 };
    let dbase = s * 59;
    let mut j: Int = 0;
    while<59> j < 59 {
      iput(out, dbase + j, iget(ex, sbase + j));
      mut j with j + 1;
    }
    mut s with s + keep;
    mut i with i + 1;
  }
  s
}

// The ascending dataset index of the record whose code == `code` (−1 if absent).
fn find_index(ex: Region, nex: Int, code: Int) -> Int {
  let mut i: Int = 0;
  let mut found: Int = 0 - 1;
  while<2010> i < nex {
    let c = iget(ex, i * 59);
    mut found with match c == code { true -> match found == (0 - 1) { true -> i     false -> found }     false -> found };
    mut i with i + 1;
  }
  found
}

// ── The multi-class margin head (9 classes × 48) — reused cores ────────────────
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

// Total margin loss over all `nex` examples at the current weights (0 at the
// shortened-set fixed point — the MEASURED word).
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

// ── The checkpoint snapshot — copy the 432 head words IFF `hit` ────────────────
// The loop bound is gated to 0 when not triggering (`lim = hit·432`) so the
// per-step call is free except at the one snapshot step (the resume-durable idiom).
fn snapshot_if(wh: Region, cp: Region, hit: Int) -> Unit {
  let lim = hit * 432;
  let mut i: Int = 0;
  while<432> i < lim {
    iput(cp, i, iget(wh, i));
    mut i with i + 1;
  }
}

// Copy the 432 head words `src -> dst` (seed a resume head from a checkpoint).
fn copy_head(src: Region, dst: Region) -> Unit {
  let mut i: Int = 0;
  while<432> i < 432 {
    iput(dst, i, iget(src, i));
    mut i with i + 1;
  }
}

// ── The FIXED-PASS trainer with a step-checkpoint + a resume gate ──────────────
// Runs EXACTLY `npass` passes (NO early stopping — the C3 replay law) over the
// `nex`-record table. An update is APPLIED only when the global step `>= start_step`
// (the resume gate: `start_step=0` trains from `wh`'s current state; `start_step=p`
// replays the suffix from a seeded checkpoint). When the post-increment step reaches
// `ckpt_at` it snapshots `wh` into `cp` (`ckpt_at<0` disables). `wh` must be
// pre-seeded (zeroed for a from-scratch run, or `cp[p]` for a resume). Returns the
// count of APPLIED updates (`npass·nex − start_step`). The while<17> bound is the
// max pass count; while<2010> the max table length.
fn train_fixed(ex: Region, nex: Int, npass: Int, start_step: Int, ckpt_at: Int,
               wh: Region, cp: Region, z: Region, dz: Region) -> Int {
  let mut ep: Int = 0;
  let mut step: Int = 0;
  let mut applied: Int = 0;
  while<17> ep < npass {
    let mut e: Int = 0;
    while<2010> e < nex {
      let apply = match step >= start_step { true -> 1     false -> 0 };
      let base = e * 59;
      let y = iget(ex, base + 1);
      scores_into(ex, base, wh, z);
      margin_grad_into(ex, base, y, z, dz);
      let mut c: Int = 0;
      while<9> c < 9 {
        let dzc = iget(dz, c) * apply;
        let mut k: Int = 0;
        while<48> k < 48 {
          let idx = c * 48 + k;
          iput(wh, idx, iget(wh, idx) - dzc * iget(ex, (base + 11) + k));
          mut k with k + 1;
        }
        mut c with c + 1;
      }
      mut applied with applied + apply;
      mut step with step + 1;
      let hit = match step == ckpt_at { true -> 1     false -> 0 };
      snapshot_if(wh, cp, hit);
      mut e with e + 1;
    }
    mut ep with ep + 1;
  }
  applied
}

// ── Weight fingerprints + the influence-delta witnesses ────────────────────────
fn wsum(wh: Region) -> Int {
  let mut i: Int = 0;
  let mut s: Int = 0;
  while<432> i < 432 {
    mut s with s + iget(wh, i);
    mut i with i + 1;
  }
  s
}

// FNV-1a-64 over `n` Int lanes of `r` from `base` (offset basis 1469598103934665603,
// prime 1099511628211; `bxor` then `imul_mod`, the product modulo 2^64) — faithful
// to emulate.py.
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

// FNV-1a of the 432 head weights (class-major flatten): the checkpoint anchor.
fn whash(wh: Region) -> Int = fnv_region(wh, 0, 432)

// 0 iff the first `n` lanes of `a` and `b` are equal, else 1 (the bit-equality
// witness — unlearn ≡ fresh, prefix reuse non-tautological).
fn regions_differ(a: Region, b: Region, n: Int) -> Int {
  let mut i: Int = 0;
  let mut diff: Int = 0;
  while<432> i < n {
    mut diff with match iget(a, i) == iget(b, i) { true -> diff     false -> 1 };
    mut i with i + 1;
  }
  diff
}

// The per-word influence delta `a − b` into `dst` ("what the game did" artifact).
fn wdiff_into(a: Region, b: Region, dst: Region, n: Int) -> Unit {
  let mut i: Int = 0;
  while<432> i < n {
    iput(dst, i, iget(a, i) - iget(b, i));
    mut i with i + 1;
  }
}

// Count of the first `n` lanes of `d` that are non-zero (delta_words).
fn count_nonzero(d: Region, n: Int) -> Int {
  let mut i: Int = 0;
  let mut c: Int = 0;
  while<432> i < n {
    mut c with match iget(d, i) == 0 { true -> c     false -> c + 1 };
    mut i with i + 1;
  }
  c
}

// Σ |d[i]| over the first `n` lanes (delta_L1).
fn abs_sum(d: Region, n: Int) -> Int {
  let mut i: Int = 0;
  let mut s: Int = 0;
  while<432> i < n {
    let v = iget(d, i);
    mut s with s + match v < 0 { true -> 0 - v     false -> v };
    mut i with i + 1;
  }
  s
}
