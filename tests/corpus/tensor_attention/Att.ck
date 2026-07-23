// Att — impl: the shared region accessors, the verdict atoms, and the pure
// first-max-wins tie rule. Public surface + the per-module-wall prose in Att.ckh.
// `put`/`lane` are the cross-module doorway that makes the attention memory
// kernels test-reachable; the verdict atoms and `argmax3` are pure scalar folds.
// One law, two call sites (Main + Probes).

mod Att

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

// One hard-attention training step (selection held constant). The strides derive
// from the column count (`rs = dvw * 8`, dense row-major); the learning rate is a
// right shift. Only the rows named in `sel` are touched by `scatter_add_rows`, so
// an unselected `v` row is bit-unchanged across the step.
fn train_step(v: Region, t: Region, sel: Region, o: Region, do: Region, dv: Region, m: usize, dvw: usize, lr_shift: Int) -> Unit {
  let rs = dvw * 8::usize;
  Tensor::gather_rows(v, sel, o, m, dvw, rs, 8::usize, rs, 8::usize);
  Tensor::backward_loss(o, t, do, m * dvw);
  Tensor::fill(dv, m * dvw, 0);
  Tensor::scatter_add_rows(do, sel, dv, m, dvw, rs, 8::usize, rs, 8::usize);
  Tensor::sgd_update(v, dv, m * dvw, lr_shift);
}

// The FIRST-MAX-WINS tie rule in pure scalars — the spec `Tensor::argmax_row`
// implements. `b` displaces `a` (index 0 → 1) only on a strict `b > a`; `c`
// displaces the running best only on a strict `c > best` — so equal scores leave
// the EARLIER index in place (a tie resolves to the lowest index). The
// match-CHOSEN-VALUE law: the index is a match expression bound to a `let`, never
// a store in an arm.
fn argmax3(a: Int, b: Int, c: Int) -> Int {
  let best_ab = match b > a { true -> b  false -> a };
  let idx_ab  = match b > a { true -> 1  false -> 0 };
  let idx     = match c > best_ab { true -> 2  false -> idx_ab };
  idx
}
