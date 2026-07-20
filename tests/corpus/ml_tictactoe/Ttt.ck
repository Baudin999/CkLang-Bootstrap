// Ttt — the tic-tac-toe kernels for the INTERACTIVE TUI. These are COPIED
// verbatim from `tests/corpus/tensor_ttt/Ttt.ck` (a corpus app compiles only its
// own dir + stdlib, so the shared kernel is copied, never cross-referenced — the
// C3/C5 stone precedent). Trimmed to the subset the TUI needs: the base-3 board
// decode, the line/parity classifiers, the retrograde perfect-play sweep (labels),
// the FROZEN 48-unit conjunction layer, the example table, and the multi-class
// margin head trained to convergence. NOTHING here is special: a board is a base-3
// integer, every op is a `Floor::load`/`store` leaf, a scalar compare/add/mul, or a
// bounded loop. NO recursion, NO `/`, NO `%`, NO float, NO new intrinsic, NO floor
// change. Predicates return Int {0,1} (the bootstrap-codegen shape — a `-> Bool`
// user fn threaded across a loop does not lower; the `count_of` precedent), combine
// with `*` (and) / `+`/compare (or), never `&&`/`||` inside a `while` in a user fn.
//
// The head is trained at startup (retrain, not embed): identical data + identical
// online order as tensor_ttt ⇒ the identical trained weights (whash
// 12898097497737624469, policy 2010/2010). The TUI plays THAT trained model.

mod Ttt

fn put(r: Region, i: usize, v: Int) -> Unit = Floor::store::<Int>(Floor::handle_at(r, i * 8::usize), v)

fn lane(r: Region, i: usize) -> Int = Floor::load::<Int>(Floor::handle_at(r, i * 8::usize))

// Int-indexed region doorway (training/inference carry Int cursors).
fn iget(r: Region, i: Int) -> Int = lane(r, i::usize)

fn iput(r: Region, i: Int, v: Int) -> Unit = put(r, i::usize, v)

// First-non-zero fold (the verdict / label combinator).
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
      rem with mut rem - p;
      d with mut d + 1;
    }
    put(cells, idx, d);
    j with mut j + 1::usize;
  }
}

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

// ── The retrograde sweep (one descending pass; perfect-play labels in `best`) ───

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
      bo  with mut match better == 1 { true -> o     false -> bo };
      bd  with mut match better == 1 { true -> d     false -> bd };
      bk  with mut match better == 1 { true -> k2    false -> bk };
      bmv with mut match better == 1 { true -> ii    false -> bmv };
      i with mut i + 1::usize;
    }

    let so  = match oppline == 1 { true -> 0 - 1     false -> match nemp == 0 { true -> 0         false -> bo } };
    let sd  = match oppline == 1 { true -> 0         false -> match nemp == 0 { true -> 0         false -> bd } };
    let smv = match oppline == 1 { true -> 0 - 1     false -> match nemp == 0 { true -> 0 - 1     false -> bmv } };
    put(outc, code::usize, match leg == 1 { true -> so     false -> 0 });
    put(dist, code::usize, match leg == 1 { true -> sd     false -> 0 });
    put(best, code::usize, match leg == 1 { true -> smv    false -> 0 });
    code with mut code - 1;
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
        p with mut p + 1;
      }
      ti with mut ti + 1;
    }
    l with mut l + 1;
  }
}

// unit(t,u,v,p) = relu([u==p] + [v==p] + [t==0] − 2): fires iff u,v hold p and t empty.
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
    k with mut k + 1;
  }
}

// ── The example table — one record per tactical state (stride 59) ──────────────
// [0] code, [1] label y (= best_move), [2..11] the 9 cells, [11..59] the 48 features.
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
      j with mut j + 1;
    }
    hidden_into(cells, units, ex, base + 11);
    e with mut e + match member == 1 { true -> 1     false -> 0 };
    i with mut i + 1;
  }
  e
}

// ── The multi-class margin head (9 classes × 48 units) ─────────────────────────

fn scores_into(ex: Region, base: Int, wh: Region, z: Region) -> Unit {
  let mut c: Int = 0;
  while<9> c < 9 {
    let mut s: Int = 0;
    let mut k: Int = 0;
    while<48> k < 48 {
      s with mut s + iget(wh, c * 48 + k) * iget(ex, (base + 11) + k);
      k with mut k + 1;
    }
    iput(z, c, s);
    c with mut c + 1;
  }
}

fn margin_grad_into(ex: Region, base: Int, y: Int, z: Region, dz: Region) -> Unit {
  let mut c: Int = 0;
  while<9> c < 9 { iput(dz, c, 0); c with mut c + 1; }
  let zy = iget(z, y);
  let mut j: Int = 0;
  while<9> j < 9 {
    let empty = match iget(ex, (base + 2) + j) == 0 { true -> 1     false -> 0 };
    let notY  = match j == y { true -> 0     false -> 1 };
    let viol  = match (1 - (zy - iget(z, j))) > 0 { true -> 1     false -> 0 };
    let hit   = (empty * notY) * viol;
    iput(dz, y, iget(dz, y) - hit);
    iput(dz, j, iget(dz, j) + hit);
    j with mut j + 1;
  }
}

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
        k with mut k + 1;
      }
      c with mut c + 1;
    }
    e with mut e + 1;
  }
}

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
      ltot with mut ltot + add;
      j with mut j + 1;
    }
    e with mut e + 1;
  }
  ltot
}

// Lean training driver: run online passes until the margin loss hits 0 (the closed
// epoch 17). No checkpoint fingerprints — the TUI needs only the converged weights,
// which are deterministic given identical data + order (the tensor_ttt witness).
fn train_head(ex: Region, nex: Int, wh: Region, z: Region, dz: Region) -> Unit {
  let mut ep: Int = 0;
  while<64> ep < 64 {
    let ltot = total_loss(ex, nex, wh, z);
    let converged = match ltot == 0 { true -> 1     false -> 0 };
    let lim = match converged == 1 { true -> 0     false -> nex };
    update_pass(ex, lim, wh, z, dz);
    ep with mut match converged == 1 { true -> 64     false -> ep + 1 };
  }
}
