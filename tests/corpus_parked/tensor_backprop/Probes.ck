// Probes — the CkLang-native `test fn` surface of the backprop stone, in two
// halves. HALF ONE: the PURE view algebra — the ONE indexing law (`offset_of`)
// generalized to the matmul operand geometry, and the free-transpose SYMMETRY
// that makes `dA = dC·Bᵀ` / `dB = Aᵀ·dC` cost zero (the stride-swap is an
// identity on addresses). HALF TWO — THE MILESTONE: the MEMORY matmul kernels
// themselves — forward `matmul`, the transposed-view backward, the descent step —
// asserted through CkLang's OWN `test fn` surface, over regions a `test fn`
// acquires and fills. Every test below PASSES.
//
// ─── THE FLOOR MOVED (re-probed 2026-07-19, this slice) ───────────────────────
// The `test fn` memory wall (debt #57) PARTIALLY FELL on the current workspace
// build (`cargo build -p ckc` at the rebased tip). The sibling stones' headers
// say a `test fn` "cannot acquire or touch memory" and "Tensor::dot/matmul …
// unreachable from a test fn"; that is NO LONGER TRUE, and this file is the
// evidence. Re-probed, with exact results:
//
//   • `Alloc::os_acquire` inside a `test fn` body → LOWERS (was the #57 root).
//   • `Floor::store::<Int>` directly in a `test fn` body → LOWERS.
//   • a `test fn` calling a CROSS-MODULE kernel that loads/stores per element
//     (`Tensor::matmul`, `Tensor::dot`, `Back::lane`) → LOWERS and RUNS GREEN.
//   • what STILL walls: a `Floor::load::<Int>` emitted in the SAME module as the
//     test fn — direct in the test body OR in a same-module helper →
//     `codegen failed: unsupported Floor IR form` at the `Floor::load::<Int>`
//     leaf. The wall is now PER-MODULE, not per-call-graph: route the region
//     READS through a module boundary (`Back::lane`) and the kernels are fully
//     test-reachable.
//
// So the memory matmul kernels are, for the FIRST TIME, proved through CkLang's
// native testing library — not merely under `fn main` (Main.ck keeps the exit-42
// proof chain as the machine-readable §8 verdict; this file proves the same
// facts as ASSERTIONS). The `os_acquire`/`Back::put` writes are the test fn's;
// the reads go through `Back::lane` (cross-module, Back.ckh's prose).
//
// NO new intrinsic, NO floor change, NO `/` in any kernel (integer-native by
// design — the descent's learning rate is a right shift). Pure CkLang.

mod Probes

// ── HALF ONE: the pure view algebra (no memory) ──────────────────────────────

// The ONE indexing law at the matmul operand geometry. A is 2×3 row-major
// (row_stride 24, col_stride 8 over Int lanes): cell (i,p) lives at byte
// (i·24)+(p·8). B is 3×2 row-major (row_stride 16): cell (p,j) at (p·16)+(j·8).
test fn offset_law_addresses_matmul_operands() effect Assert {
  Assert::equal(Tensor::offset_of(0::usize, 0::usize, 24::usize, 8::usize), 0::usize, "A(0,0) at byte 0");
  Assert::equal(Tensor::offset_of(1::usize, 2::usize, 24::usize, 8::usize), 40::usize, "A(1,2) at byte 40 (last A cell)");
  Assert::equal(Tensor::offset_of(0::usize, 1::usize, 24::usize, 8::usize), 8::usize, "A(0,1) at byte 8");
  Assert::equal(Tensor::offset_of(2::usize, 1::usize, 16::usize, 8::usize), 40::usize, "B(2,1) at byte 40 (last B cell)");
  Assert::equal(Tensor::offset_of(1::usize, 0::usize, 16::usize, 8::usize), 16::usize, "B(1,0) at byte 16");
}

// THE FREE TRANSPOSE, generalized to the matmul geometry: cell (i,p) of A under
// (rs,cs) is the SAME byte as cell (p,i) of the transposed view Aᵀ under the
// SWAPPED pair (cs,rs). This symmetry — `offset_of(i,p,rs,cs) ==
// offset_of(p,i,cs,rs)` — is WHY the backward pass needs no data movement: Aᵀ and
// Bᵀ are the same regions walked with the stride pair reversed.
test fn transpose_symmetry_at_matmul_geometry() effect Assert {
  Assert::equal(
    Tensor::offset_of(1::usize, 2::usize, 24::usize, 8::usize),
    Tensor::offset_of(2::usize, 1::usize, 8::usize, 24::usize),
    "A(1,2) and Aᵀ(2,1) are the same byte");
  Assert::equal(
    Tensor::offset_of(0::usize, 2::usize, 24::usize, 8::usize),
    Tensor::offset_of(2::usize, 0::usize, 8::usize, 24::usize),
    "A(0,2) and Aᵀ(2,0) are the same byte");
  Assert::equal(
    Tensor::offset_of(2::usize, 1::usize, 16::usize, 8::usize),
    Tensor::offset_of(1::usize, 2::usize, 8::usize, 16::usize),
    "B(2,1) and Bᵀ(1,2) are the same byte");
  Assert::equal(
    Tensor::offset_of(1::usize, 1::usize, 24::usize, 8::usize),
    Tensor::offset_of(1::usize, 1::usize, 8::usize, 24::usize),
    "on the diagonal the swap is an identity");
}

// ── HALF TWO: the MEMORY matmul kernels, natively tested (the milestone) ──────

// The forward `matmul`: C := A·B over acquired regions, checked cell-for-cell
// against the hand table (58, 64, 139, 154). A `test fn` acquires the region,
// fills A and B, calls the kernel, and reads C back — all through the module
// boundary (`Back`), so every load/store lowers.
test fn matmul_forward_reproduces_hand_C() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let a = Alloc::slice(region, 0::usize, 48::usize);
  let b = Alloc::slice(region, 48::usize, 48::usize);
  let c = Alloc::slice(region, 96::usize, 32::usize);
  Back::put(a, 0::usize, 1); Back::put(a, 1::usize, 2); Back::put(a, 2::usize, 3);
  Back::put(a, 3::usize, 4); Back::put(a, 4::usize, 5); Back::put(a, 5::usize, 6);
  Back::put(b, 0::usize, 7); Back::put(b, 1::usize, 8); Back::put(b, 2::usize, 9);
  Back::put(b, 3::usize, 10); Back::put(b, 4::usize, 11); Back::put(b, 5::usize, 12);
  Tensor::matmul(a, b, c, 2::usize, 3::usize, 2::usize, 24::usize, 8::usize, 16::usize, 8::usize, 16::usize, 8::usize);
  Assert::equal(Back::lane(c, 0::usize), 58, "C(0,0) = 58");
  Assert::equal(Back::lane(c, 1::usize), 64, "C(0,1) = 64");
  Assert::equal(Back::lane(c, 2::usize), 139, "C(1,0) = 139");
  Assert::equal(Back::lane(c, 3::usize), 154, "C(1,1) = 154");
  Alloc::os_release(region);
}

// THE ZERO-COST-TRANSPOSE GRADIENT LAW (MM-2): the backward pass IS the forward
// kernel over transposed views. Two proofs in one test: (1) `backward_a` /
// `backward_b` reproduce the hand-derived dA / dB; (2) `backward_a` is BYTE-FOR-
// BYTE the SAME as a RAW `matmul` with B's stride pair swapped by hand — the
// wrapper adds no logic, only the swap.
test fn backward_is_forward_over_transposed_views() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let a  = Alloc::slice(region, 0::usize, 48::usize);
  let b  = Alloc::slice(region, 48::usize, 48::usize);
  let dc = Alloc::slice(region, 96::usize, 32::usize);
  let da = Alloc::slice(region, 128::usize, 48::usize);
  let db = Alloc::slice(region, 176::usize, 48::usize);
  let da_raw = Alloc::slice(region, 224::usize, 48::usize);
  Back::put(a, 0::usize, 1); Back::put(a, 1::usize, 2); Back::put(a, 2::usize, 3);
  Back::put(a, 3::usize, 4); Back::put(a, 4::usize, 5); Back::put(a, 5::usize, 6);
  Back::put(b, 0::usize, 7); Back::put(b, 1::usize, 8); Back::put(b, 2::usize, 9);
  Back::put(b, 3::usize, 10); Back::put(b, 4::usize, 11); Back::put(b, 5::usize, 12);
  Back::put(dc, 0::usize, 1); Back::put(dc, 1::usize, 2); Back::put(dc, 2::usize, 3); Back::put(dc, 3::usize, 4);
  // dA = dC·Bᵀ and dB = Aᵀ·dC through the named wrappers.
  Tensor::backward_a(dc, b, da, 2::usize, 3::usize, 2::usize, 16::usize, 8::usize, 16::usize, 8::usize, 24::usize, 8::usize);
  Tensor::backward_b(a, dc, db, 2::usize, 3::usize, 2::usize, 24::usize, 8::usize, 16::usize, 8::usize, 16::usize, 8::usize);
  // The SAME dA via a RAW matmul with B's pair swapped BY HAND (16,8 -> 8,16).
  Tensor::matmul(dc, b, da_raw, 2::usize, 2::usize, 3::usize, 16::usize, 8::usize, 8::usize, 16::usize, 24::usize, 8::usize);
  // dA hand table: [[23,29,35],[53,67,81]].
  Assert::equal(Back::lane(da, 0::usize), 23, "dA(0,0) = 23");
  Assert::equal(Back::lane(da, 2::usize), 35, "dA(0,2) = 35");
  Assert::equal(Back::lane(da, 5::usize), 81, "dA(1,2) = 81");
  // dB hand table: [[13,18],[17,24],[21,30]].
  Assert::equal(Back::lane(db, 0::usize), 13, "dB(0,0) = 13");
  Assert::equal(Back::lane(db, 3::usize), 24, "dB(1,1) = 24");
  Assert::equal(Back::lane(db, 5::usize), 30, "dB(2,1) = 30");
  // The wrapper IS the raw swapped matmul — identical, lane for lane.
  Assert::equal(Back::lane(da, 0::usize), Back::lane(da_raw, 0::usize), "backward_a == raw matmul with B swapped, lane 0");
  Assert::equal(Back::lane(da, 3::usize), Back::lane(da_raw, 3::usize), "… lane 3");
  Assert::equal(Back::lane(da, 5::usize), Back::lane(da_raw, 5::usize), "… lane 5");
  Alloc::os_release(region);
}

// The forward-transpose identity: `matmul(Bᵀ, Aᵀ) = Cᵀ = (A·B)ᵀ` — the same
// kernel with ALL strides swapped yields C's transpose, for free.
test fn matmul_all_swapped_is_C_transpose() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let a  = Alloc::slice(region, 0::usize, 48::usize);
  let b  = Alloc::slice(region, 48::usize, 48::usize);
  let ct = Alloc::slice(region, 96::usize, 32::usize);
  Back::put(a, 0::usize, 1); Back::put(a, 1::usize, 2); Back::put(a, 2::usize, 3);
  Back::put(a, 3::usize, 4); Back::put(a, 4::usize, 5); Back::put(a, 5::usize, 6);
  Back::put(b, 0::usize, 7); Back::put(b, 1::usize, 8); Back::put(b, 2::usize, 9);
  Back::put(b, 3::usize, 10); Back::put(b, 4::usize, 11); Back::put(b, 5::usize, 12);
  Tensor::matmul(b, a, ct, 2::usize, 3::usize, 2::usize, 8::usize, 16::usize, 8::usize, 24::usize, 16::usize, 8::usize);
  Assert::equal(Back::lane(ct, 0::usize), 58, "Cᵀ(0,0) = 58 = C(0,0)");
  Assert::equal(Back::lane(ct, 1::usize), 139, "Cᵀ(0,1) = 139 = C(1,0)");
  Assert::equal(Back::lane(ct, 2::usize), 64, "Cᵀ(1,0) = 64 = C(0,1)");
  Assert::equal(Back::lane(ct, 3::usize), 154, "Cᵀ(1,1) = 154 = C(1,1)");
  Alloc::os_release(region);
}

// MM-3: one gradient-descent step on A against a target C* STRICTLY decreases the
// loss — the matmul substrate learns. Forward → sse (L0) → backward_loss →
// backward_a (dA = dC·Bᵀ) → sgd_update (A -= dA>>10) → re-forward → sse (L1).
// Hand table: L0 = 6400, one step lands A' = [[0,1,2],[3,4,5]], L1 = 538.
test fn descent_step_decreases_loss() effect Assert {
  let region = Alloc::os_acquire(65536::usize);
  let a   = Alloc::slice(region, 0::usize, 48::usize);
  let b   = Alloc::slice(region, 48::usize, 48::usize);
  let cp  = Alloc::slice(region, 96::usize, 32::usize);
  let tg  = Alloc::slice(region, 128::usize, 32::usize);
  let dcg = Alloc::slice(region, 160::usize, 32::usize);
  let dad = Alloc::slice(region, 192::usize, 48::usize);
  Back::put(a, 0::usize, 1); Back::put(a, 1::usize, 2); Back::put(a, 2::usize, 3);
  Back::put(a, 3::usize, 4); Back::put(a, 4::usize, 5); Back::put(a, 5::usize, 6);
  Back::put(b, 0::usize, 7); Back::put(b, 1::usize, 8); Back::put(b, 2::usize, 9);
  Back::put(b, 3::usize, 10); Back::put(b, 4::usize, 11); Back::put(b, 5::usize, 12);
  Back::put(tg, 0::usize, 18); Back::put(tg, 1::usize, 24); Back::put(tg, 2::usize, 99); Back::put(tg, 3::usize, 114);
  Tensor::matmul(a, b, cp, 2::usize, 3::usize, 2::usize, 24::usize, 8::usize, 16::usize, 8::usize, 16::usize, 8::usize);
  let loss0 = Tensor::sse(cp, tg, 4::usize);
  Tensor::backward_loss(cp, tg, dcg, 4::usize);
  Tensor::backward_a(dcg, b, dad, 2::usize, 3::usize, 2::usize, 16::usize, 8::usize, 16::usize, 8::usize, 24::usize, 8::usize);
  Tensor::sgd_update(a, dad, 6::usize, 10);
  Tensor::matmul(a, b, cp, 2::usize, 3::usize, 2::usize, 24::usize, 8::usize, 16::usize, 8::usize, 16::usize, 8::usize);
  let loss1 = Tensor::sse(cp, tg, 4::usize);
  Assert::equal(loss0, 6400, "initial loss L0 = 6400");
  Assert::equal(loss1, 538, "post-step loss L1 = 538");
  Assert::equal(loss0 > loss1, true, "the matmul substrate learned: L0 > L1 (strict decrease)");
  Alloc::os_release(region);
}
