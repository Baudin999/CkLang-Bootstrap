// Tensor — impl: the geometric view over one region, pure CkLang over `Alloc`
// offset arithmetic. Public surface + the view/ABI/fence/purity prose in
// Tensor.ckh. Nothing here allocates, nothing copies, nothing is special: a
// tensor is a coordinate system (the strides) projected over a region the
// caller already fenced, and every op below is `while<N>` loops + the one
// indexing law + the floor's load/store leaves. NO new intrinsic, NO floor
// change, NO per-type arm anywhere.
//
// LOAD/STORE SPELLING (the honest bootstrap): the element access rides
// `Floor::load`/`store::<Int>` over `Floor::address_at` DIRECTLY — the
// `Bytes.ck` idiom — because the `Alloc::read`/`write` generic doorway does
// not lower yet (`alloc_roundtrip`'s note: they await the cross-module
// generic-instantiation slice; today `Floor::load::<T>` inside `Alloc::read`
// is an unsupported Floor IR form under codegen). When that doorway lands,
// these five sites re-spell to `Alloc::read`/`write` — a re-spelling, not a
// semantic change, exactly like the record ABI.
//
// ABI SHAPE (the floor the compiler has today). The `record Tensor2D`
// (declared in the header) is the CALLER'S model — the app constructs it and
// reads its fields. It is NOT passed across these function boundaries as one
// value: a `Tensor2D` is 6 words (Region + 4 scalars), and the bootstrap
// record-ABI reliably crosses only 2-word records by value. So each op takes
// the Region + the scalar geometry it needs (every arg ≤ 2 words) — the
// `Wayward` spelling, applied to strides. When the `ValueRepr::Record`
// word-list ABI lands, these MAY be re-spelled over `t: Tensor2D` — a
// re-spelling, not a semantic change.

mod Tensor

// The ONE indexing law: logical cell `(r, c)` under byte strides
// `(row_stride, col_stride)` lives at byte `(r * row_stride) + (c * col_stride)`.
// Everything geometric — row-major walk, transposed walk, sub-tensor bases —
// is this law under different scalars; `matvec` calls it per element. Pure
// scalar arithmetic (no memory), so it is natively `test fn`-provable, and the
// free-transpose property IS the symmetry `offset_of(r, c, rs, cs) ==
// offset_of(c, r, cs, rs)`.
fn offset_of(r: usize, c: usize, row_stride: usize, col_stride: usize) -> usize =
  (r * row_stride) + (c * col_stride)

// The 1-D dot product over dense 8-byte `Int` lanes — the innermost kernel of
// every neural layer. A clean loop-carried `let mut` pair (cursor +
// accumulator, the register law); the 4096 ceiling is the bounded-everything
// choice — a longer vector EXCEEDS the declared bound and raises
// `IterationBound::Exceeded`, never spins.
fn dot(a: Region, b: Region, len: usize) -> Int {
  let mut i: usize = 0::usize;
  let mut acc: Int = 0;
  while<4096> i < len {
    let av = Floor::load::<Int>(Floor::address_at(a, i * 8::usize));
    let bv = Floor::load::<Int>(Floor::address_at(b, i * 8::usize));
    mut acc with acc + (av * bv);
    mut i with i + 1::usize;
  }
  acc
}

// The strided matrix–vector product: `out[r] = sum over c of mat[(r,c)] * vec[c]`
// with `mat[(r,c)]` addressed by the indexing law. The strides make the walk
// order the CALLER'S choice: row-major scalars walk `M`, the swapped scalars
// walk `Mᵀ` over the SAME untouched region — transposition is a view change,
// zero data movement. `vec`/`out` are dense lanes (`col`-indexed / `row`-indexed).
fn matvec(mat: Region, rows: usize, cols: usize, row_stride: usize, col_stride: usize, vec: Region, out: Region) -> Unit {
  let mut r: usize = 0::usize;
  while<4096> r < rows {
    let mut c: usize = 0::usize;
    let mut acc: Int = 0;
    while<4096> c < cols {
      let m = Floor::load::<Int>(Floor::address_at(mat, offset_of(r, c, row_stride, col_stride)));
      let v = Floor::load::<Int>(Floor::address_at(vec, c * 8::usize));
      mut acc with acc + (m * v);
      mut c with c + 1::usize;
    }
    Floor::store::<Int>(Floor::address_at(out, r * 8::usize), acc);
    mut r with r + 1::usize;
  }
}

// The general strided matrix multiply: `C[M,N] := A[M,K] · B[K,N]`, every
// operand a strided VIEW over its own region. The triple loop is the ONE
// indexing law three times: `A(i,p)`, `B(p,j)`, `C(i,j)` each addressed by
// `offset_of` under that operand's own `(row_stride, col_stride)`. Because the
// geometry rides as scalars, ANY operand may be a TRANSPOSED view — pass its
// stride pair SWAPPED (and its extents read the other way) and you have
// multiplied by its transpose, with ZERO data movement: `Aᵀ` is `A`'s region
// with `(a_rs, a_cs)` handed over as `(a_cs, a_rs)`. This is the whole payoff —
// the backward pass (`backward_a`/`backward_b` below) is nothing but this kernel
// called with a stride pair swapped. Accumulate in `Int` (fixed-point, no float
// drift); the inner `acc` is the register law, reset per `(i, j)`. The form is
// `:=` (overwrite): `C` is written, not read; the `+=` variant would seed `acc`
// from `C(i,j)` (a one-line change, not shipped — fresh gradient buffers want
// overwrite). The three `4096` ceilings are the shared bounded-everything choice
// (as `dot`/`matvec`); `M`/`N`/`K` past it EXCEED the bound and raise
// `IterationBound::Exceeded`, never spin. NO new intrinsic, NO floor change.
fn matmul(a: Region, b: Region, c: Region, m: usize, k: usize, n: usize, a_rs: usize, a_cs: usize, b_rs: usize, b_cs: usize, c_rs: usize, c_cs: usize) -> Unit {
  let mut i: usize = 0::usize;
  while<4096> i < m {
    let mut j: usize = 0::usize;
    while<4096> j < n {
      let mut p: usize = 0::usize;
      let mut acc: Int = 0;
      while<4096> p < k {
        let av = Floor::load::<Int>(Floor::address_at(a, offset_of(i, p, a_rs, a_cs)));
        let bv = Floor::load::<Int>(Floor::address_at(b, offset_of(p, j, b_rs, b_cs)));
        mut acc with acc + (av * bv);
        mut p with p + 1::usize;
      }
      Floor::store::<Int>(Floor::address_at(c, offset_of(i, j, c_rs, c_cs)), acc);
      mut j with j + 1::usize;
    }
    mut i with i + 1::usize;
  }
}

// The rectifier — `max(x, 0)` as a branch (no float math, no abs trick): the
// activation half of the single-neuron forward `relu(dot(w, x, len) + bias)`.
fn relu(x: Int) -> Int {
  match x > 0 {
    true  -> x
    false -> 0
  }
}

// ── The training half — explicit gradients over the same strided geometry ──
//
// The forward pass above (`dot`) computes a scalar `y = Σ w·x`; the four PURE
// scalar laws below are the reverse-mode chain rule for that node, and the
// Region kernels further down are thin `while<N>` memory wrappers that apply
// them per lane. The split is deliberate: the scalar cores are natively
// `test fn`-provable (no memory), the Region wrappers are not (the memory wall
// follows the call graph — Probes.ckh prose). NO new intrinsic, NO floor change.

// The residual: `err = pred − truth`. The signed distance a prediction sits
// from its target; the seed of both the loss and the upstream gradient. Pure.
fn err_of(pred: Int, truth: Int) -> Int = pred - truth

// The squared-error loss of one residual: `loss = err · err`. Always ≥ 0
// (a product of a value with itself), zero IFF `err == 0`, and symmetric
// (`loss(e) == loss(0 − e)` — the sign squares away). Fixed-point `Int`, no
// float drift. Pure scalar — the `test fn`-provable core of `sse` below.
fn loss(err: Int) -> Int = err * err

// The upstream gradient dL/dpred for `loss = err²`: `2·err`, spelled as one add
// (`err + err`) so no literal-2 multiply is needed. This is the `dy` the dot
// node's backward receives — the scalar that flows back into every weight lane.
fn dloss(err: Int) -> Int = err + err

// Backward of `y = Σ w·x` w.r.t. a WEIGHT lane: `dw[i] = dy · x[i]`. The
// activation that lane saw, scaled by the upstream gradient — the chain rule,
// one lane. Pure scalar; `backward_dot` calls it per element.
fn grad_w(dy: Int, x: Int) -> Int = dy * x

// Backward of `y = Σ w·x` w.r.t. an INPUT lane: `dx[i] = dy · w[i]`. The mirror
// of `grad_w` — the weight that lane multiplied, scaled by the upstream
// gradient. Pure scalar; the symmetry `grad_w(dy, a) == grad_x(dy, a)` IS the
// dot product's own commutativity in each lane.
fn grad_x(dy: Int, w: Int) -> Int = dy * w

// The scalar SGD update of one weight: `w := w − (dw >> lr_shift)`. The learning
// rate is a RIGHT SHIFT, never a divide (debt #51 — no `/`): `lr = 1 / 2^lr_shift`.
// The shift is arithmetic (`Floor::sshr`, the signed `Shr` impl), so a negative
// `dw` (weight below target) floors toward −∞ and the update ADDS — the last,
// smallest correction lands the weight exactly on target rather than stalling.
// Pure scalar; `sgd_update` calls it per lane.
fn sgd_step(w: Int, dw: Int, lr_shift: Int) -> Int = w - (dw >> lr_shift)

// The vector loss: `sse = Σ loss(err_of(pred[i], truth[i]))` over dense 8-byte
// lanes — the total squared error the loop drives to zero. A thin memory
// wrapper over the PURE `err_of`/`loss` cores; the `4096` ceiling is the
// bounded-everything choice, shared with `dot`. Both regions fence `len * 8`.
fn sse(pred: Region, truth: Region, len: usize) -> Int {
  let mut i: usize = 0::usize;
  let mut acc: Int = 0;
  while<4096> i < len {
    let p = Floor::load::<Int>(Floor::address_at(pred, i * 8::usize));
    let t = Floor::load::<Int>(Floor::address_at(truth, i * 8::usize));
    mut acc with acc + loss(err_of(p, t));
    mut i with i + 1::usize;
  }
  acc
}

// The dot node's backward, per lane: writes `dw[i] = dy · x[i]` and
// `dx[i] = dy · w[i]` for the whole weight/input vector, given the single
// upstream scalar `dy`. Four dense lanes (`w`/`x` read, `dw`/`dx` written) — but
// every access is one region through one `Floor::load`/`store` leaf and the
// arithmetic delegates to the pure `grad_w`/`grad_x` cores, so the body stays
// lean (no two-region call — RouteParser §7). All four regions fence `len * 8`;
// `dw`/`dx` must not alias `w`/`x`.
fn backward_dot(w: Region, x: Region, dy: Int, dw: Region, dx: Region, len: usize) -> Unit {
  let mut i: usize = 0::usize;
  while<4096> i < len {
    let xi = Floor::load::<Int>(Floor::address_at(x, i * 8::usize));
    let wi = Floor::load::<Int>(Floor::address_at(w, i * 8::usize));
    Floor::store::<Int>(Floor::address_at(dw, i * 8::usize), grad_w(dy, xi));
    Floor::store::<Int>(Floor::address_at(dx, i * 8::usize), grad_x(dy, wi));
    mut i with i + 1::usize;
  }
}

// The SGD update, per lane: `w[i] := sgd_step(w[i], dw[i], lr_shift)` in place
// over the whole weight vector. A thin memory wrapper over the pure `sgd_step`
// core; two regions, one loop. `w` and `dw` fence `len * 8`.
fn sgd_update(w: Region, dw: Region, len: usize, lr_shift: Int) -> Unit {
  let mut i: usize = 0::usize;
  while<4096> i < len {
    let wi = Floor::load::<Int>(Floor::address_at(w, i * 8::usize));
    let di = Floor::load::<Int>(Floor::address_at(dw, i * 8::usize));
    Floor::store::<Int>(Floor::address_at(w, i * 8::usize), sgd_step(wi, di, lr_shift));
    mut i with i + 1::usize;
  }
}

// ── The matmul backward — the SAME kernel over transposed views ──
//
// The reverse-mode gradients of `C[M,N] = A[M,K]·B[K,N]` are, exactly:
//   dA[M,K] = dC[M,N] · Bᵀ[N,K]     dB[K,N] = Aᵀ[K,M] · dC[M,N]
// and BOTH are `matmul` calls — NO new kernel logic, pure STRIDE ALGEBRA. `Bᵀ`
// is `B`'s region with its stride pair swapped; `Aᵀ` is `A`'s with its pair
// swapped. The two wrappers below are the whole backward pass: each is ONE
// `matmul` call with one operand's `(row_stride, col_stride)` handed over
// reversed and the multiply's `(M, K, N)` re-labelled for the new shapes. That a
// transpose costs zero — no copy, no second kernel — is the free-transpose payoff
// stated in code. `dA`/`dB` are the fresh dense gradient buffers (`:=`).

// Backward w.r.t. A: `dA[M,K] = dC[M,N] · Bᵀ`. The forward geometry `(M, K, N)`
// is passed as-is; internally this is `matmul` at dims `(M, N, K)` with `B`'s
// stride pair SWAPPED (`b_cs, b_rs`) — the transpose is a view, not a copy.
fn backward_a(dc: Region, b: Region, da: Region, m: usize, k: usize, n: usize, dc_rs: usize, dc_cs: usize, b_rs: usize, b_cs: usize, da_rs: usize, da_cs: usize) -> Unit =
  matmul(dc, b, da, m, n, k, dc_rs, dc_cs, b_cs, b_rs, da_rs, da_cs)

// Backward w.r.t. B: `dB[K,N] = Aᵀ · dC[M,N]`. Forward geometry `(M, K, N)` as-is;
// internally `matmul` at dims `(K, M, N)` with `A`'s stride pair SWAPPED
// (`a_cs, a_rs`) — `Aᵀ` a view over the SAME untouched region.
fn backward_b(a: Region, dc: Region, db: Region, m: usize, k: usize, n: usize, a_rs: usize, a_cs: usize, dc_rs: usize, dc_cs: usize, db_rs: usize, db_cs: usize) -> Unit =
  matmul(a, dc, db, k, m, n, a_cs, a_rs, dc_rs, dc_cs, db_rs, db_cs)

// The upstream gradient of the squared-error loss over the FLATTENED output:
// `dout[i] = dloss(err_of(pred[i], truth[i])) = 2·(pred[i] − truth[i])`. The
// `dC` that feeds `backward_a`/`backward_b` when the objective is
// `Σ (C − C*)²`. A thin dense-lane wrapper over the pure `err_of`/`dloss` cores,
// exactly like `sse` — `len` is `M·N`, the output read row-major dense.
fn backward_loss(pred: Region, truth: Region, dout: Region, len: usize) -> Unit {
  let mut i: usize = 0::usize;
  while<4096> i < len {
    let p = Floor::load::<Int>(Floor::address_at(pred, i * 8::usize));
    let t = Floor::load::<Int>(Floor::address_at(truth, i * 8::usize));
    Floor::store::<Int>(Floor::address_at(dout, i * 8::usize), dloss(err_of(p, t)));
    mut i with i + 1::usize;
  }
}

// ── The attention half — hard (argmax) selection over the same geometry ──
//
// Hard, integer-native single-head attention: `S = Q·Kᵀ` (matmul, K's strides
// swapped — the free transpose), `sel = argmax_row(S)` (first-max-wins),
// `O = gather_rows(V, sel)`, and — selection held constant — the backward
// `dV[sel] += dO` (scatter_add_rows). NO softmax, NO exp, NO `/`, NO float — every
// op below is a compare, an add, or a load/store leaf under the ONE indexing law.

// The 2-argument max — `max(a, b)` as a branch, the sibling of `relu` (`max(x,0)`).
// The second-best/margin arithmetic of hard attention. Pure scalar, no memory.
fn max2(a: Int, b: Int) -> Int {
  match a > b {
    true  -> a
    false -> b
  }
}

// Fill `len` dense lanes of `r` with `v` — the general buffer initializer (zero a
// gradient buffer, seed a sentinel). Thin `while<N>` wrapper over the store leaf;
// the 4096 ceiling is the shared bounded-everything choice. `r` fences `len * 8`.
fn fill(r: Region, len: usize, v: Int) -> Unit {
  let mut i: usize = 0::usize;
  while<4096> i < len {
    Floor::store::<Int>(Floor::address_at(r, i * 8::usize), v);
    mut i with i + 1::usize;
  }
}

// The argmax of one strided row: the index of the FIRST maximal element,
// DETERMINISTIC first-max-wins. The running best (`best_j`/`best_v`) is replaced
// ONLY on a strict `>` — an equal later element leaves the earlier index in place,
// so a tie resolves to the LOWEST index, reproducibly (the tie rule, pinned by a
// deliberate tie in the attention stone). `best_v` seeds from column 0; the loop
// scans `1..n`. The replace is the match-CHOSEN-VALUE law (a store/assign never
// sits in a `match` arm — plan_training.md §6.1): `mut … with match repl { … }`.
fn argmax_row(s: Region, row: usize, n: usize, row_stride: usize, col_stride: usize) -> usize {
  let mut j: usize = 1::usize;
  let mut best_j: usize = 0::usize;
  let mut best_v: Int = Floor::load::<Int>(Floor::address_at(s, offset_of(row, 0::usize, row_stride, col_stride)));
  while<4096> j < n {
    let v = Floor::load::<Int>(Floor::address_at(s, offset_of(row, j, row_stride, col_stride)));
    let repl = v > best_v;
    mut best_j with match repl { true -> j     false -> best_j };
    mut best_v with match repl { true -> v     false -> best_v };
    mut j with j + 1::usize;
  }
  best_j
}

// The per-row argmax: `sel[i] = argmax_row(s, i, …)` for every row, written as an
// `Int` lane (`bj::Int` — the index materialized into the lane). `sel` is the
// hard-attention selection vector, computed once with `Q`/`K` frozen. Reads `s`,
// writes `sel` (dense `m` lanes).
fn argmax_rows(s: Region, sel: Region, m: usize, n: usize, row_stride: usize, col_stride: usize) -> Unit {
  let mut i: usize = 0::usize;
  while<4096> i < m {
    let bj = argmax_row(s, i, n, row_stride, col_stride);
    Floor::store::<Int>(Floor::address_at(sel, i * 8::usize), bj::Int);
    mut i with i + 1::usize;
  }
}

// Gather rows by index: `o[i, ·] = v[sel[i], ·]`. The selection lane is read back
// as an `Int` and used as a `usize` row index (`si::usize`) into the ONE indexing
// law. The OUTPUT of hard attention — loads/stores only, no arithmetic. `v` is the
// `[n, dv]` value view, `o` the `[m, dv]` output, each under its own stride pair.
fn gather_rows(v: Region, sel: Region, o: Region, m: usize, dv: usize, v_rs: usize, v_cs: usize, o_rs: usize, o_cs: usize) -> Unit {
  let mut i: usize = 0::usize;
  while<4096> i < m {
    let si = Floor::load::<Int>(Floor::address_at(sel, i * 8::usize));
    let mut c: usize = 0::usize;
    while<4096> c < dv {
      let val = Floor::load::<Int>(Floor::address_at(v, offset_of(si::usize, c, v_rs, v_cs)));
      Floor::store::<Int>(Floor::address_at(o, offset_of(i, c, o_rs, o_cs)), val);
      mut c with c + 1::usize;
    }
    mut i with i + 1::usize;
  }
}

// Scatter-ADD rows by index: `dv_out[sel[i], ·] += do[i, ·]`, accumulating (a
// value row selected by several queries sums their gradients). The BACKWARD of
// hard attention, selection held CONSTANT. It touches ONLY the rows named in
// `sel`, so any row never selected is left BIT-UNCHANGED (its gradient is exactly
// zero). The read-add-store is one lane; the caller zeroes `dv_out` first for the
// pure gradient, or seeds a sentinel to witness the unselected rows survive.
fn scatter_add_rows(do: Region, sel: Region, dv_out: Region, m: usize, dv: usize, do_rs: usize, do_cs: usize, dv_rs: usize, dv_cs: usize) -> Unit {
  let mut i: usize = 0::usize;
  while<4096> i < m {
    let si = Floor::load::<Int>(Floor::address_at(sel, i * 8::usize));
    let mut c: usize = 0::usize;
    while<4096> c < dv {
      let g = Floor::load::<Int>(Floor::address_at(do, offset_of(i, c, do_rs, do_cs)));
      let cur = Floor::load::<Int>(Floor::address_at(dv_out, offset_of(si::usize, c, dv_rs, dv_cs)));
      Floor::store::<Int>(Floor::address_at(dv_out, offset_of(si::usize, c, dv_rs, dv_cs)), cur + g);
      mut c with c + 1::usize;
    }
    mut i with i + 1::usize;
  }
}

// ── The nonlinearity half — elementwise ReLU as a stored bitmask ──
//
// The FIRST activation with a gradient THROUGH it (tensor_xor: the hidden layer
// that lets a net learn XOR — a line cannot). ReLU is expressed as a pure BIT law,
// no branch: a mask `∈ {0, −1}` is derived from each pre-activation's SIGN once at
// forward time and STORED to its own region; the forward `H = preH & mask` and the
// backward `dpreH = dH & mask` are then the SAME bitwise-AND over that stored mask.
// Two pure scalar cores (`relu_mask_of`, `masked_of`, `test fn`-provable) + two thin
// `while<N>` Region wrappers (`relu_mask_grid`, `masked_grid`) — the established
// core/wrapper split. Three floor leaves only: `sshr`, `bnot`, `band` — all pure
// 1:1 scalar-ISA intrinsics, NO new intrinsic, NO floor change, NO float.

// The NON-STRICT (≥ 0) ReLU mask of one pre-activation, as a branchless bit trick:
// `sshr(x, 63)` smears the sign bit across the whole word — 0 when x ≥ 0, −1 (all
// ones) when x < 0 — and `bnot` flips it, giving −1 (all ones) when x ≥ 0 and 0 when
// x < 0. So the mask is −1 (pass-through) exactly when x ≥ 0, INCLUDING x = 0. This
// is DELIBERATELY the non-strict convention — distinct from `relu`'s strict `x > 0`
// branch: at a zero pre-activation the gradient PASSES (x = 0 sits on the active
// side), the choice a moving-mask training run must make consistently. Pure scalar;
// `relu_mask_grid` stores it per cell.
fn relu_mask_of(x: Int) -> Int = Floor::bnot::<Int>(Floor::sshr::<Int>(x, 63))

// Apply a stored mask to one value lane: `band(a, mask)` — the ONE bitwise-AND law
// at BOTH ends of the nonlinearity. Forward `H = preH & mask` (a survives when
// mask = −1, is zeroed when mask = 0 — exactly ReLU); backward `dpreH = dH & mask`
// (the gradient passes through the SAME mask the forward stored). With
// `mask ∈ {0, −1}` this is identity-or-zero — the multiplicative ReLU as pure bits.
// Pure scalar; `masked_grid` calls it per cell.
fn masked_of(a: Int, mask: Int) -> Int = Floor::band::<Int>(a, mask)

// Store the ReLU mask of a strided M×H pre-activation grid to its OWN region:
// `mask[i,c] = relu_mask_of(pre[i,c])` (−1 where pre ≥ 0, else 0). Computed at
// FORWARD time and reused verbatim by the backward pass — never recomputed from the
// activation, whose sign at the zeroed lanes is already lost (hazard: the mask is a
// datum). Thin `while<N>` walk over the ONE indexing law; the 4096 ceilings are the
// shared bounded-everything choice. Reads `pre`, writes `mask`.
fn relu_mask_grid(pre: Region, mask: Region, m: usize, h: usize, pre_rs: usize, pre_cs: usize, mask_rs: usize, mask_cs: usize) -> Unit {
  let mut i: usize = 0::usize;
  while<4096> i < m {
    let mut c: usize = 0::usize;
    while<4096> c < h {
      let pv = Floor::load::<Int>(Floor::address_at(pre, offset_of(i, c, pre_rs, pre_cs)));
      Floor::store::<Int>(Floor::address_at(mask, offset_of(i, c, mask_rs, mask_cs)), relu_mask_of(pv));
      mut c with c + 1::usize;
    }
    mut i with i + 1::usize;
  }
}

// Apply a stored mask over a strided M×H grid: `out[i,c] = masked_of(a[i,c],
// mask[i,c]) = a[i,c] & mask[i,c]`. The SAME kernel serves both ends of the ReLU —
// forward `H = preH & mask` and backward `dpreH = dH & mask` — each reusing the mask
// `relu_mask_grid` stored (the mask is a datum, not a recomputation). Thin `while<N>`
// walk over the indexing law; reads `a`/`mask`, writes `out` (each a strided view
// over its own region).
fn masked_grid(a: Region, mask: Region, out: Region, m: usize, h: usize, a_rs: usize, a_cs: usize, mask_rs: usize, mask_cs: usize, out_rs: usize, out_cs: usize) -> Unit {
  let mut i: usize = 0::usize;
  while<4096> i < m {
    let mut c: usize = 0::usize;
    while<4096> c < h {
      let av = Floor::load::<Int>(Floor::address_at(a, offset_of(i, c, a_rs, a_cs)));
      let mv = Floor::load::<Int>(Floor::address_at(mask, offset_of(i, c, mask_rs, mask_cs)));
      Floor::store::<Int>(Floor::address_at(out, offset_of(i, c, out_rs, out_cs)), masked_of(av, mv));
      mut c with c + 1::usize;
    }
    mut i with i + 1::usize;
  }
}
