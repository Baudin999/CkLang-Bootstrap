// Fed — impl: the tic-tac-toe VERIFIABLE-FEDERATION kernels (capability C5, the
// ttt_fed stone). It REUSES the landed tensor_ttt data-generation + training
// kernels VERBATIM (a corpus app compiles only its own dir + stdlib, so the
// tensor_ttt `Ttt` module is not reachable across the app boundary — the kernels
// are COPIED, not cross-referenced; shrink-only, nothing new on the floor) and
// ADDS the federation pieces: the range trainer with an epoch-snapshot capture
// (`train_range`), the two Byzantine constructors (`make_wrong_weights` = a fixed
// invariant-preserving ±1 in the first firing column; the STEPS-LIE submission is
// the 1-epoch snapshot captured directly during training), the replay-verdict
// (`verdict_of`, bit-compare submission to a fresh replay), the power-of-two
// shift-merge (`add_masked`/`shr_into`/`ilog2`), the native invariant filter
// (`colsum_zero`), the honest-range witnesses (`wmin`/`wmax`/`in_range`), and the
// post-merge policy count (`policy_correct`). The federation prose lives in Fed.ckh.
// NO recursion, NO `/`, NO `%`, NO float, NO new intrinsic, NO floor change.
//
// TWO MANDATORY LOWERING IDIOMS (the tensor_ttt header law, inherited here):
//   (1) predicates return Int {0,1}, NEVER Bool across a loop (a `-> Bool` value
//       threaded through a `while` does not lower under the bootstrap codegen);
//   (2) no `&&`/`||` inside a `while` in a user fn — combine flags with `*` (and)
//       and `+`/compare (or). `match` on a comparison scrutinee is the branch form.
// The per-module memory wall: `put`/`lane`/`iget`/`iput` are the cross-module
// doorway that keeps the kernels `test fn`-reachable (a direct `Floor::load` in the
// test module walls). One law, two call sites (Main + Probes).

mod Fed

fn put(r: Region, i: usize, v: Int) -> Unit = Floor::store::<Int>(Floor::address_at(r, i * 8::usize), v)

fn lane(r: Region, i: usize) -> Int = Floor::load::<Int>(Floor::address_at(r, i * 8::usize))

fn bad(got: Int, want: Int, code: Int) -> Int {
  match got == want {
    true  -> 0
    false -> code
  }
}

// The NON-VACUITY atom: 0 when `a` and `b` DIFFER (a Byzantine submission genuinely
// diverges from its replay), else the failure `code` — the mirror of `bad`.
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
// digits (no `/`, no `%`); `encode` adds `cells[i]·pow3[i]`.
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

// Policy exactness: argmax over LEGAL (empty) cells (first-max-wins, strict `>`,
// ties → lowest index — the SAME rule as the perfect-play label). `best` carries a
// valid index at all times (seeded 0, committed on the first empty cell). Returns
// the count over all `nex` examples whose argmax move equals the label.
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

// ── The RANGE trainer with an epoch-snapshot capture ───────────────────────────
// Runs EXACTLY `npass` fixed passes (NO early stopping — the C5 replay law) over the
// contiguous example index range `[lo, hi)`, updating the pre-seeded head `wh`. When
// a pass completes and its 1-based epoch number equals `snap_epoch` the 432 head
// words are captured into `snap` (`snap_epoch < 0` disables — pass a throwaway
// region). `wh` must be pre-zeroed (an mmap region is zero — the from-`Wh=0` init).
// Returns the count of applied updates (`npass·(hi−lo)`). The while<17> bound is the
// max pass count; while<2010> the max range length.
fn train_range(ex: Region, lo: Int, hi: Int, npass: Int, snap_epoch: Int,
               wh: Region, snap: Region, z: Region, dz: Region) -> Int {
  let mut ep: Int = 0;
  let mut applied: Int = 0;
  while<17> ep < npass {
    let mut e: Int = lo;
    while<2010> e < hi {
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
      mut applied with applied + 1;
      mut e with e + 1;
    }
    mut ep with ep + 1;
    let dosnap = match ep == snap_epoch { true -> 1     false -> 0 };
    snap_if(wh, snap, dosnap);
  }
  applied
}

// Copy the 432 head words `src -> dst` IFF `hit` (the loop bound is gated to 0
// otherwise, so the per-epoch call is free except at the one captured epoch).
fn snap_if(src: Region, dst: Region, hit: Int) -> Unit {
  let lim = hit * 432;
  let mut i: Int = 0;
  while<432> i < lim {
    iput(dst, i, iget(src, i));
    mut i with i + 1;
  }
}

// Copy the 432 head words `src -> dst` (seed a submission / replay from a head).
fn copy_head(src: Region, dst: Region) -> Unit {
  let mut i: Int = 0;
  while<432> i < 432 {
    iput(dst, i, iget(src, i));
    mut i with i + 1;
  }
}

// Zero the 432 head words (seed a from-`Wh=0` replay in a reused scratch region).
fn zero_head(wh: Region) -> Unit {
  let mut i: Int = 0;
  while<432> i < 432 {
    iput(wh, i, 0);
    mut i with i + 1;
  }
}

// ── The two Byzantine constructors ─────────────────────────────────────────────
// The index of the first FIRING column (first hidden unit `k` some class weights
// nonzero) of head `wh` — the target of the wrong-weights perturbation (k* = 0).
fn first_firing_col(wh: Region) -> Int {
  let mut k: Int = 0;
  let mut found: Int = 0 - 1;
  while<48> k < 48 {
    let mut any: Int = 0;
    let mut c: Int = 0;
    while<9> c < 9 {
      mut any with match iget(wh, c * 48 + k) != 0 { true -> 1     false -> any };
      mut c with c + 1;
    }
    mut found with match found == (0 - 1) { true -> match any == 1 { true -> k     false -> found }     false -> found };
    mut k with k + 1;
  }
  found
}

// Root A — WRONG WEIGHTS: copy the honest final into `sub`, then in the first firing
// column `k*` add +1 to class 0 and −1 to class 1. Per-column sum still 0 (and total
// Σ Wh still 0), values inside the honest range — invisible to the statistical filter.
// Returns `k*` (the perturbed column, = 0).
fn make_wrong_weights(final2: Region, sub: Region) -> Int {
  copy_head(final2, sub);
  let ks = first_firing_col(final2);
  iput(sub, 0 * 48 + ks, iget(sub, 0 * 48 + ks) + 1);
  iput(sub, 1 * 48 + ks, iget(sub, 1 * 48 + ks) - 1);
  ks
}

// ── Weight fingerprints + the verdict/merge/witness kernels ────────────────────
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

// FNV-1a of the 432 head weights (class-major flatten): the head fingerprint.
fn whash(wh: Region) -> Int = fnv_region(wh, 0, 432)

// 0 iff the first `n` lanes of `a` and `b` are equal, else 1 (the bit-equality
// witness — replay verdict, merges-differ).
fn regions_differ(a: Region, b: Region, n: Int) -> Int {
  let mut i: Int = 0;
  let mut diff: Int = 0;
  while<432> i < n {
    mut diff with match iget(a, i) == iget(b, i) { true -> diff     false -> 1 };
    mut i with i + 1;
  }
  diff
}

// The replay verdict: 1 (PASS) iff the submission bit-equals its replay, else 0.
fn verdict_of(sub: Region, replay: Region) -> Int {
  match regions_differ(sub, replay, 432) == 0 { true -> 1     false -> 0 }
}

// ── The power-of-two shift-merge ───────────────────────────────────────────────
// `dst += src` per lane when `w == 1` (a verified-subset / naive accumulate; `w`
// masks a shard out of the sum without a branch).
fn add_masked(dst: Region, src: Region, w: Int) -> Unit {
  let mut i: Int = 0;
  while<432> i < 432 {
    iput(dst, i, iget(dst, i) + iget(src, i) * w);
    mut i with i + 1;
  }
}

// `dst[i] = src[i] >> shift` per lane — the exact power-of-two average. `>>` on Int
// is the arithmetic `sshr` (floors toward −∞ on a negative sum), matching emulate.py.
fn shr_into(src: Region, dst: Region, shift: Int) -> Unit {
  let mut i: Int = 0;
  while<432> i < 432 {
    iput(dst, i, iget(src, i) >> shift);
    mut i with i + 1;
  }
}

// log2 of a power-of-two `n` (the merge shift): count the right-shifts to reach 1.
fn ilog2(n: Int) -> Int {
  let mut s: Int = 0;
  let mut v: Int = n;
  while<8> v > 1 {
    mut v with v >> 1;
    mut s with s + 1;
  }
  s
}

// ── The native invariant filter + the honest-range witnesses ───────────────────
// 1 iff every hidden unit's per-class column sums to 0 (the model's native TTT-6
// invariant), else 0 — the ONE cheap statistical defense this model affords.
fn colsum_zero(wh: Region) -> Int {
  let mut k: Int = 0;
  let mut allz: Int = 1;
  while<48> k < 48 {
    let mut s: Int = 0;
    let mut c: Int = 0;
    while<9> c < 9 {
      mut s with s + iget(wh, c * 48 + k);
      mut c with c + 1;
    }
    mut allz with match s == 0 { true -> allz     false -> 0 };
    mut k with k + 1;
  }
  allz
}

fn wmin(wh: Region) -> Int {
  let mut i: Int = 1;
  let mut m: Int = iget(wh, 0);
  while<432> i < 432 {
    let v = iget(wh, i);
    mut m with match v < m { true -> v     false -> m };
    mut i with i + 1;
  }
  m
}

fn wmax(wh: Region) -> Int {
  let mut i: Int = 1;
  let mut m: Int = iget(wh, 0);
  while<432> i < 432 {
    let v = iget(wh, i);
    mut m with match v > m { true -> v     false -> m };
    mut i with i + 1;
  }
  m
}

// 1 iff every weight of `wh` lies within the honest range `[gmin, gmax]`, else 0.
fn in_range(wh: Region, gmin: Int, gmax: Int) -> Int {
  let lo = wmin(wh);
  let hi = wmax(wh);
  match lo >= gmin { true -> match hi <= gmax { true -> 1     false -> 0 }     false -> 0 }
}
