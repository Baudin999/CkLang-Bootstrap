// Probes — the CkLang-native `test fn` surface of the attention stone, in two
// halves. HALF ONE: the PURE logic — the first-max-wins tie rule (`argmax3`) and
// the margin arithmetic (`max2`), plus the free-transpose address symmetry that
// makes `S = Q·Kᵀ` ONE matmul. HALF TWO: the MEMORY kernels — the forward
// (scores-via-matmul + argmax + gather), the argmax tie broken over a real region,
// the SPARSE-ROUTING backward (the crown: non-selected rows EXACTLY zero /
// BIT-UNCHANGED), and one descent step (loss decreases, the un-routed row frozen)
// — asserted through CkLang's OWN `test fn` surface, over regions a `test fn`
// acquires and fills. Every test below PASSES.
//
// THE PER-MODULE MEMORY WALL (the Back.ckh erratum, plan_training.md §6.5). A
// `test fn` may `os_acquire`/`Floor::store` directly and may call a CROSS-MODULE
// kernel that loads/stores per element (`Tensor::matmul`, `Tensor::argmax_rows`,
// `Tensor::gather_rows`, `Tensor::scatter_add_rows`, `Att::train_step`) — those
// LOWER and run green. What still walls is a `Floor::load` emitted in THIS module;
// so every region READ routes through `Att::lane` (one module boundary away). NO
// new intrinsic, NO floor change, NO softmax/exp/`/`/float — pure CkLang.

mod Probes

// ── HALF ONE: the pure logic (no memory) ─────────────────────────────────────

// The FIRST-MAX-WINS tie rule in pure scalars — the spec `Tensor::argmax_row`
// implements. A strict `>` replaces the running best, so a TIE resolves to the
// LOWEST index. The deliberate tie `(6,6,·)` picks index 0; `(·,9,9)` picks the
// EARLIER 9 at index 1.
test fn argmax3_first_max_wins_breaks_ties_low() effect Assert {
  Assert::equal(Att::argmax3(6, 3, 3), 0, "clear max at 0");
  Assert::equal(Att::argmax3(3, 6, 3), 1, "clear max at 1");
  Assert::equal(Att::argmax3(3, 3, 6), 2, "clear max at 2");
  Assert::equal(Att::argmax3(6, 6, 4), 0, "tie (6,6) → lowest index 0");
  Assert::equal(Att::argmax3(4, 9, 9), 1, "tie (9,9) → first at index 1");
  Assert::equal(Att::argmax3(5, 5, 5), 0, "three-way tie → index 0");
}

// The margin arithmetic: `max2` (the sibling of `relu`) and the margin
// `m = S[sel] − max2(other two)`. Row 0 is confident (margin 3 ≥ δ=1); the tie
// row's margin is EXACTLY 0 — deterministic selection, but the margin flags the
// ambiguity.
test fn max2_and_margin_arithmetic() effect Assert {
  Assert::equal(Tensor::max2(3, 3), 3, "max2 of equals");
  Assert::equal(Tensor::max2(6, 4), 6, "max2 picks the larger");
  Assert::equal(6 - Tensor::max2(3, 3), 3, "confident row 0 margin = 3 (≥ δ)");
  Assert::equal(6 - Tensor::max2(6, 4), 0, "tie row margin = 0 (ambiguity signal)");
}

// THE FREE TRANSPOSE that makes `S = Q·Kᵀ` one matmul: K's cell (j,d) under
// (rs,cs)=(16,8) is the SAME byte as Kᵀ's cell (d,j) under the SWAPPED pair
// (8,16). This address symmetry is why scoring needs no data movement — the
// matmul reads K with its stride pair reversed.
test fn scores_ride_a_transposed_view() effect Assert {
  Assert::equal(
    Tensor::offset_of(2::usize, 1::usize, 16::usize, 8::usize),
    Tensor::offset_of(1::usize, 2::usize, 8::usize, 16::usize),
    "K(2,1) and Kᵀ(1,2) are the same byte");
  Assert::equal(
    Tensor::offset_of(0::usize, 1::usize, 16::usize, 8::usize),
    Tensor::offset_of(1::usize, 0::usize, 8::usize, 16::usize),
    "K(0,1) and Kᵀ(1,0) are the same byte");
}

// ── HALF TWO: the MEMORY kernels, natively tested ────────────────────────────

// The forward: S := Q·Kᵀ (matmul, K swapped) → sel := argmax_rows (first-max-wins)
// → O := gather(V, sel), checked against the hand tables. A `test fn` acquires the
// region, fills Q/K/V, calls the kernels, reads back through `Att` — every
// load/store lowers.
test fn forward_reproduces_hand_attention() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let q   = Alloc::slice(region, 0::usize, 48::usize);
  let k   = Alloc::slice(region, 48::usize, 48::usize);
  let s   = Alloc::slice(region, 96::usize, 72::usize);
  let sel = Alloc::slice(region, 168::usize, 24::usize);
  let v   = Alloc::slice(region, 192::usize, 48::usize);
  let o   = Alloc::slice(region, 240::usize, 48::usize);
  Att::put(q, 0::usize, 3); Att::put(q, 1::usize, 0); Att::put(q, 2::usize, 0);
  Att::put(q, 3::usize, 3); Att::put(q, 4::usize, 2); Att::put(q, 5::usize, 2);
  Att::put(k, 0::usize, 2); Att::put(k, 1::usize, 1); Att::put(k, 2::usize, 1);
  Att::put(k, 3::usize, 2); Att::put(k, 4::usize, 1); Att::put(k, 5::usize, 1);
  Att::put(v, 0::usize, 10); Att::put(v, 1::usize, 11); Att::put(v, 2::usize, 20);
  Att::put(v, 3::usize, 21); Att::put(v, 4::usize, 30); Att::put(v, 5::usize, 31);
  Tensor::matmul(q, k, s, 3::usize, 2::usize, 3::usize, 16::usize, 8::usize, 8::usize, 16::usize, 24::usize, 8::usize);
  Tensor::argmax_rows(s, sel, 3::usize, 3::usize, 24::usize, 8::usize);
  Tensor::gather_rows(v, sel, o, 3::usize, 2::usize, 16::usize, 8::usize, 16::usize, 8::usize);
  // scores S = [[6,3,3],[3,6,3],[6,6,4]]
  Assert::equal(Att::lane(s, 0::usize), 6, "S(0,0) = 6");
  Assert::equal(Att::lane(s, 4::usize), 6, "S(1,1) = 6");
  Assert::equal(Att::lane(s, 6::usize), 6, "S(2,0) = 6 (tie left)");
  Assert::equal(Att::lane(s, 7::usize), 6, "S(2,1) = 6 (tie right)");
  Assert::equal(Att::lane(s, 8::usize), 4, "S(2,2) = 4");
  // selection [0,1,0] — row 2 is the tie, first-max-wins → 0
  Assert::equal(Att::lane(sel, 0::usize), 0, "sel[0] = 0");
  Assert::equal(Att::lane(sel, 1::usize), 1, "sel[1] = 1");
  Assert::equal(Att::lane(sel, 2::usize), 0, "sel[2] = 0 (tie → lowest index)");
  // output O = V[sel]: [[10,11],[20,21],[10,11]]
  Assert::equal(Att::lane(o, 0::usize), 10, "O(0,0) = V[0][0] = 10");
  Assert::equal(Att::lane(o, 2::usize), 20, "O(1,0) = V[1][0] = 20");
  Assert::equal(Att::lane(o, 4::usize), 10, "O(2,0) = V[0][0] = 10 (routed like q0)");
  Alloc::os_release(region);
}

// The argmax tie broken over a REAL strided region (not just scalars): a row-major
// 2×3 score buffer (rs=24, cs=8), row 0 = [6,6,4] and row 1 = [5,9,9]. Each row's
// tie resolves to the LOWEST index, deterministically. `argmax_rows` writes the
// per-row indices into a separate `sel` region (never clobbering `s`).
test fn argmax_row_breaks_tie_to_lowest_index() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let s   = Alloc::slice(region, 0::usize, 48::usize);   // 2×3, rs=24, cs=8
  let sel = Alloc::slice(region, 48::usize, 16::usize);  // 2 lanes
  // row 0 = [6,6,4] (lanes 0,1,2) ; row 1 = [5,9,9] (lanes 3,4,5).
  Att::put(s, 0::usize, 6); Att::put(s, 1::usize, 6); Att::put(s, 2::usize, 4);
  Att::put(s, 3::usize, 5); Att::put(s, 4::usize, 9); Att::put(s, 5::usize, 9);
  Tensor::argmax_rows(s, sel, 2::usize, 3::usize, 24::usize, 8::usize);
  Assert::equal(Att::lane(sel, 0::usize), 0, "argmax of [6,6,4] = 0 (first max wins)");
  Assert::equal(Att::lane(sel, 1::usize), 1, "argmax of [5,9,9] = 1 (first of the tied maxima)");
  // and the raw single-row kernel agrees on row 1.
  let idx = Tensor::argmax_row(s, 1::usize, 3::usize, 24::usize, 8::usize);
  Assert::equal(idx::Int, 1, "argmax_row(row 1) = 1 directly");
  Alloc::os_release(region);
}

// THE SPARSE-ROUTING GRADIENT LAW (ATT-2, the crown): the backward of hard
// attention routes dO to the selected V rows and leaves every un-selected row
// EXACTLY zero / BIT-UNCHANGED — a bit-assertion the integer substrate makes that
// float autodiff cannot. dO = [[1,2],[3,4],[5,6]], sel = [0,1,0]. Row 0 is
// selected TWICE (q0 and q2) → scatter-ADD accumulates dO[0]+dO[2]; row 2 is never
// selected.
test fn sparse_backward_routes_and_leaves_unselected_untouched() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let sel = Alloc::slice(region, 0::usize, 24::usize);
  let dob = Alloc::slice(region, 24::usize, 48::usize);
  let dvz = Alloc::slice(region, 72::usize, 48::usize);
  let dvs = Alloc::slice(region, 120::usize, 48::usize);
  Att::put(sel, 0::usize, 0); Att::put(sel, 1::usize, 1); Att::put(sel, 2::usize, 0);
  Att::put(dob, 0::usize, 1); Att::put(dob, 1::usize, 2); Att::put(dob, 2::usize, 3);
  Att::put(dob, 3::usize, 4); Att::put(dob, 4::usize, 5); Att::put(dob, 5::usize, 6);
  // zero-init → pure gradient: dV[0]=[6,8], dV[1]=[3,4], dV[2]=[0,0] (EXACTLY zero).
  Tensor::fill(dvz, 6::usize, 0);
  Tensor::scatter_add_rows(dob, sel, dvz, 3::usize, 2::usize, 16::usize, 8::usize, 16::usize, 8::usize);
  Assert::equal(Att::lane(dvz, 0::usize), 6, "dV[0][0] = dO[0]+dO[2] = 1+5 = 6 (accumulated)");
  Assert::equal(Att::lane(dvz, 1::usize), 8, "dV[0][1] = 2+6 = 8 (accumulated)");
  Assert::equal(Att::lane(dvz, 2::usize), 3, "dV[1][0] = dO[1] = 3");
  Assert::equal(Att::lane(dvz, 3::usize), 4, "dV[1][1] = 4");
  Assert::equal(Att::lane(dvz, 4::usize), 0, "dV[2][0] = 0 EXACTLY — never selected");
  Assert::equal(Att::lane(dvz, 5::usize), 0, "dV[2][1] = 0 EXACTLY — never selected");
  // sentinel-init → the BIT-UNCHANGED proof: row 2 sentinel survives verbatim.
  Att::put(dvs, 0::usize, 900); Att::put(dvs, 1::usize, 901); Att::put(dvs, 2::usize, 910);
  Att::put(dvs, 3::usize, 911); Att::put(dvs, 4::usize, 920); Att::put(dvs, 5::usize, 921);
  Tensor::scatter_add_rows(dob, sel, dvs, 3::usize, 2::usize, 16::usize, 8::usize, 16::usize, 8::usize);
  Assert::equal(Att::lane(dvs, 0::usize), 906, "dV[0][0] = 900 + 6 (sentinel + routed grad)");
  Assert::equal(Att::lane(dvs, 2::usize), 913, "dV[1][0] = 910 + 3");
  Assert::equal(Att::lane(dvs, 4::usize), 920, "dV[2][0] = 920 BIT-UNCHANGED (sentinel survives)");
  Assert::equal(Att::lane(dvs, 5::usize), 921, "dV[2][1] = 921 BIT-UNCHANGED (sentinel survives)");
  Alloc::os_release(region);
}

// ATT-3: one attention training step on V (selection frozen) STRICTLY decreases
// the loss AND leaves the un-routed V row bit-unchanged. L0 = 8843; after one
// `train_step` (lr = shift 3), L1 < L0; V[2] (never selected) is still [30,31].
test fn descent_step_decreases_loss_and_freezes_unrouted_row() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let sel = Alloc::slice(region, 0::usize, 24::usize);
  let vt  = Alloc::slice(region, 24::usize, 48::usize);
  let tt  = Alloc::slice(region, 72::usize, 48::usize);
  let ot  = Alloc::slice(region, 120::usize, 48::usize);
  let dot = Alloc::slice(region, 168::usize, 48::usize);
  let dvt = Alloc::slice(region, 216::usize, 48::usize);
  Att::put(sel, 0::usize, 0); Att::put(sel, 1::usize, 1); Att::put(sel, 2::usize, 0);
  Att::put(vt, 0::usize, 10); Att::put(vt, 1::usize, 11); Att::put(vt, 2::usize, 20);
  Att::put(vt, 3::usize, 21); Att::put(vt, 4::usize, 30); Att::put(vt, 5::usize, 31);
  Att::put(tt, 0::usize, 40); Att::put(tt, 1::usize, 50); Att::put(tt, 2::usize, 60);
  Att::put(tt, 3::usize, 70); Att::put(tt, 4::usize, 40); Att::put(tt, 5::usize, 50);
  Tensor::gather_rows(vt, sel, ot, 3::usize, 2::usize, 16::usize, 8::usize, 16::usize, 8::usize);
  let loss0 = Tensor::sse(ot, tt, 6::usize);
  Assert::equal(loss0, 8843, "initial loss L0 = 8843");
  Att::train_step(vt, tt, sel, ot, dot, dvt, 3::usize, 2::usize, 3);
  Tensor::gather_rows(vt, sel, ot, 3::usize, 2::usize, 16::usize, 8::usize, 16::usize, 8::usize);
  let loss1 = Tensor::sse(ot, tt, 6::usize);
  Assert::equal(loss0 > loss1, true, "the attention substrate learned: L0 > L1 (strict decrease)");
  Assert::equal(Att::lane(vt, 4::usize), 30, "un-routed V[2][0] still 30 after the step (frozen)");
  Assert::equal(Att::lane(vt, 5::usize), 31, "un-routed V[2][1] still 31 after the step (frozen)");
  Alloc::os_release(region);
}
