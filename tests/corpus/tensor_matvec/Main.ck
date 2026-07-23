// tensor_matvec — the tensor-as-geometric-view stone: dot product, strided
// matrix–vector product, the FREE TRANSPOSE (same region, swapped strides),
// and the single-neuron forward pass `relu(dot + bias)` — the "AI hello
// world" — all pure CkLang over `Tensor.ck` + `Alloc`, fixed-point `Int`
// lanes, zero allocation beyond one up-front fenced region.
//
// THE RUN (`fn main`, the exit-42 proof chain):
//   1. carves one 65536-byte region into a 3×4 matrix M = [[1..4],[5..8],
//      [9..12]] (row-major: row_stride 32, col_stride 8), vectors and outs;
//   2. dot([1,2,3],[4,5,6]) = 32;
//   3. M · [1,2,3,4] via the row-major view → [30, 70, 110] — the geometry
//      rides the `Tensor2D` record (the CALLER'S model: record literal built,
//      fields projected at the call — never passed as one value; see
//      Tensor.ckh's ABI prose);
//   4. Mᵀ · [1,1,1] via the SAME region with the stride pair (and rows/cols)
//      swapped → [15, 18, 21, 24] — no transpose op ran, no byte moved: the
//      transpose IS the swapped scalars;
//   5. the neuron: relu(dot([1,2,3],[4,5,6]) + bias) → bias −30 fires (2),
//      bias −100 rectifies to 0.
//   Exit 42 iff every value matches; a distinct code (10..19) names the first
//   failing check (`first`/`bad`, the proof-chain fold).
//
// THE NATIVE TESTS (`test fn` + `Assert`, the dogfood_tests pattern): the
// pure halves — `relu` and the indexing law `offset_of` (including the
// transpose symmetry `offset_of(r,c,rs,cs) == offset_of(c,r,cs,rs)`) — are
// asserted through CkLang's OWN testing surface. The memory kernels stay
// under `fn main`: a `test fn` body cannot acquire memory today
// (`Alloc::os_acquire` is unlowered on the test-fn emission path, and a
// Region-typed test-fn param does not resolve — debt #57, named by the
// dogfood probe). When that wall falls, the `fn main` chain's checks migrate
// to `test fn`s over an acquired region — assertions unchanged.

mod Main

// --- fn main: the memory kernels (the exit-42 proof chain) -----------------

// Write Int `v` into lane `lane` of `r` (lanes are 8-byte).
fn put(r: Region, lane: usize, v: Int) -> Unit = Floor::store::<Int>(Floor::address_at(r, lane * 8::usize), v)

// Read lane `lane` of `r`.
fn lane(r: Region, lane: usize) -> Int = Floor::load::<Int>(Floor::address_at(r, lane * 8::usize))

// One check: 0 when `got == want`, else the check's failure code.
fn bad(got: Int, want: Int, code: Int) -> Int {
  match got == want {
    true  -> 0
    false -> code
  }
}

// First-failure-wins fold: keep an earlier failure, else take the next result.
fn first(sofar: Int, next: Int) -> Int {
  match sofar == 0 {
    true  -> next
    false -> sofar
  }
}

// The 3×4 matrix, row-major: [[1,2,3,4],[5,6,7,8],[9,10,11,12]].
fn fill_matrix(m: Region) -> Unit {
  put(m, 0::usize, 1);  put(m, 1::usize, 2);  put(m, 2::usize, 3);  put(m, 3::usize, 4);
  put(m, 4::usize, 5);  put(m, 5::usize, 6);  put(m, 6::usize, 7);  put(m, 7::usize, 8);
  put(m, 8::usize, 9);  put(m, 9::usize, 10); put(m, 10::usize, 11); put(m, 11::usize, 12);
}

fn main() -> Int {
  let region = Alloc::os_acquire(65536::usize);
  let mat  = Alloc::slice(region, 0::usize, 96::usize);
  let vec4 = Alloc::slice(region, 96::usize, 32::usize);
  let vec3 = Alloc::slice(region, 128::usize, 24::usize);
  let out3 = Alloc::slice(region, 160::usize, 24::usize);
  let out4 = Alloc::slice(region, 192::usize, 32::usize);
  let wa   = Alloc::slice(region, 224::usize, 24::usize);
  let xa   = Alloc::slice(region, 248::usize, 24::usize);

  fill_matrix(mat);
  put(vec4, 0::usize, 1); put(vec4, 1::usize, 2); put(vec4, 2::usize, 3); put(vec4, 3::usize, 4);
  put(vec3, 0::usize, 1); put(vec3, 1::usize, 1); put(vec3, 2::usize, 1);
  put(wa, 0::usize, 1); put(wa, 1::usize, 2); put(wa, 2::usize, 3);
  put(xa, 0::usize, 4); put(xa, 1::usize, 5); put(xa, 2::usize, 6);

  // (2) the innermost kernel: dot([1,2,3],[4,5,6]) = 4 + 10 + 18 = 32.
  let d = Tensor::dot(wa, xa, 3::usize);

  // (3) M · [1,2,3,4] through the CALLER'S model: the `Tensor2D` record is
  // built and its fields projected at the call — the record itself never
  // crosses the fn boundary (Tensor.ckh's ABI prose).
  let t = Tensor2D { region: mat, rows: 3::usize, cols: 4::usize, row_stride: 32::usize, col_stride: 8::usize };
  Tensor::matvec(t.region, t.rows, t.cols, t.row_stride, t.col_stride, vec4, out3);

  // (4) Mᵀ · [1,1,1]: the SAME region, the stride pair and extents swapped —
  // the free transpose. Row r of Mᵀ is column r of M: [1,5,9] etc.
  Tensor::matvec(mat, 4::usize, 3::usize, 8::usize, 32::usize, vec3, out4);

  // (5) the neuron: relu(dot + bias), firing and rectified.
  let bias_fire = 0 - 30;
  let bias_dead = 0 - 100;
  let n_fire = Tensor::relu(d + bias_fire);
  let n_dead = Tensor::relu(d + bias_dead);

  // The verdict fold — first failing check names itself (10..19), else 42.
  let v = first(bad(d, 32, 10),
          first(bad(lane(out3, 0::usize), 30, 11),
          first(bad(lane(out3, 1::usize), 70, 12),
          first(bad(lane(out3, 2::usize), 110, 13),
          first(bad(lane(out4, 0::usize), 15, 14),
          first(bad(lane(out4, 1::usize), 18, 15),
          first(bad(lane(out4, 2::usize), 21, 16),
          first(bad(lane(out4, 3::usize), 24, 17),
          first(bad(n_fire, 2, 18),
                bad(n_dead, 0, 19))))))))));
  match v == 0 {
    true  -> 42
    false -> v
  }
}
