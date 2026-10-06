// Cmp — impl: the shared region accessors, the verdict atoms, the pure composed-
// function algebra, and the two training-STEP kernels. Public surface + the
// two-stage / certificate / freezing prose in Cmp.ckh. `put`/`lane` are the
// cross-module doorway that makes the composition memory kernels test-reachable;
// the verdict atoms and `dot2`/`layer` are pure scalar folds; `block_step` and
// `compose_step` REUSE the `Tensor.ck` training kernels — nothing new on the
// floor, nothing duplicated. One law, two call sites (Main + Probes).

mod Cmp

fn put(r: Region, i: usize, v: Int) -> Unit = Floor::store::<Int>(Floor::address_at(r, i * 8::usize), v)

fn lane(r: Region, i: usize) -> Int = Floor::load::<Int>(Floor::address_at(r, i * 8::usize))

fn bad(got: Int, want: Int, code: Int) -> Int {
  match got == want {
    true  -> 0
    false -> code
  }
}

fn bad_gt(hi: Int, lo: Int, code: Int) -> Int {
  match hi > lo {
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

// The PURE 2-lane block forward — `fb = a·b` over two lanes, no memory. The
// certified block output is `dot2(16, 16, 1, 1) = 32`; the pre-convergence points
// (`dot2(0,0,1,1)=0`, `dot2(8,8,1,1)=16`) trace the certified trajectory as pure
// scalars.
fn dot2(a0: Int, a1: Int, b0: Int, b1: Int) -> Int = (a0 * b0) + (a1 * b1)

// The PURE new-layer forward — the scalar layer that consumes the frozen block's
// output `h`. The composed function is `layer(Wn, dot2(Wb.., x..))`; at the
// learned scale `Wn = 4` and `h = 32` it reproduces the target `128`.
fn layer(w: Int, h: Int) -> Int = w * h

// ONE stage-1 block training step (the tensor_train recipe over the 2-lane block,
// the RouteParser::step framing — each region-taking call its own statement).
// forward `pred = dot(wb, x)`, loss, backward `dwb = dloss·x` / `dxb = dloss·wb`,
// update `wb -= dwb >> lr_shift`. Returns the PRE-update loss so the caller plots
// the curve. Pure REUSE of `Tensor::dot`/`backward_dot`/`sgd_update`.
fn block_step(wb: Region, x: Region, dwb: Region, dxb: Region, truth: Int, lr_shift: Int) -> Int {
  let pred = Tensor::dot(wb, x, 2::usize);
  let err = Tensor::err_of(pred, truth);
  let ls = Tensor::loss(err);
  let dy = Tensor::dloss(err);
  Tensor::backward_dot(wb, x, dy, dwb, dxb, 2::usize);
  Tensor::sgd_update(wb, dwb, 2::usize, lr_shift);
  ls
}

// ONE stage-2 composition training step — the block held FROZEN, `wn` trained.
// (1) the frozen block forward `h = dot(wb, x)` reads `wb` IN PLACE (injection by
// reference — the same region, no copy); (2) `h` is materialized into `hvec`;
// (3) the new layer `pred = dot(wn, hvec)`; (4) the FULL backward — `dwn = dloss·h`
// AND `dxn = dloss·wn` (the gradient flowing back to the block boundary, the
// machinery run in full); (5) `sgd_update(wn, …)` ALONE. `wb` is NEVER passed to
// `sgd_update`, so it is bit-unchanged across the step: freezing is the update
// simply not addressed to that region. Returns the PRE-update loss.
fn compose_step(wb: Region, x: Region, hvec: Region, wn: Region, tgt: Region, dwn: Region, dxn: Region, lr_shift: Int) -> Int {
  let h = Tensor::dot(wb, x, 2::usize);
  Cmp::put(hvec, 0::usize, h);
  let pred = Tensor::dot(wn, hvec, 1::usize);
  let t = Cmp::lane(tgt, 0::usize);
  let err = Tensor::err_of(pred, t);
  let ls = Tensor::loss(err);
  let dy = Tensor::dloss(err);
  Tensor::backward_dot(wn, hvec, dy, dwn, dxn, 1::usize);
  Tensor::sgd_update(wn, dwn, 1::usize, lr_shift);
  ls
}
