// Back — impl: the shared region accessors + verdict atoms. Public surface and
// the "floor moved" prose in Back.ckh. `put`/`lane` are the cross-module doorway
// that makes the memory kernels test-reachable (the per-module wall); the verdict
// atoms are pure scalar folds. One law, two call sites (Main + Probes).

mod Back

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
