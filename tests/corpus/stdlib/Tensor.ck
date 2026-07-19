// Tensor — impl: the geometric view over one region, pure CkLang over `Alloc`
// offset arithmetic. Public surface + the view/ABI/fence/purity prose in
// Tensor.ckh. Nothing here allocates, nothing copies, nothing is special: a
// tensor is a coordinate system (the strides) projected over a region the
// caller already fenced, and every op below is `while<N>` loops + the one
// indexing law + the floor's load/store leaves. NO new intrinsic, NO floor
// change, NO per-type arm anywhere.
//
// LOAD/STORE SPELLING (the honest bootstrap): the element access rides
// `Floor::load`/`store::<Int>` over `Floor::handle_at` DIRECTLY — the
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
    let av = Floor::load::<Int>(Floor::handle_at(a, i * 8::usize));
    let bv = Floor::load::<Int>(Floor::handle_at(b, i * 8::usize));
    acc with mut acc + (av * bv);
    i with mut i + 1::usize;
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
      let m = Floor::load::<Int>(Floor::handle_at(mat, offset_of(r, c, row_stride, col_stride)));
      let v = Floor::load::<Int>(Floor::handle_at(vec, c * 8::usize));
      acc with mut acc + (m * v);
      c with mut c + 1::usize;
    }
    Floor::store::<Int>(Floor::handle_at(out, r * 8::usize), acc);
    r with mut r + 1::usize;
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
