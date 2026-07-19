// Race — impl: the drag-race's PURE cores. Public surface + prose in Race.ckh.
// Every body is pure scalar arithmetic over the floor — no memory, no effect —
// so a `test fn` (Probes.ck) can hold every one, and Main.ck calls the exact
// same definitions it runs over regions. One law, two call sites.

mod Race

// The race shape in closed form.
fn replicas_c() -> Int   = 10
fn iters_c() -> Int      = 8
fn ops_per_step() -> Int = 4

// The static op total: the product of the three factors (4 × 8 × 10 = 320).
fn derived_ops() -> Int = (ops_per_step() * iters_c()) * replicas_c()

// One requirement: 0 when it holds, else the check's failure code.
fn req(ok: Bool, code: Int) -> Int {
  match ok {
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

// The digit-accumulate step: `acc*10 + (byte − 48)`, no `/`, no `%` (debt #51).
fn accum_digit(acc: Int, byte: Int) -> Int = (acc * 10) + (byte - 48)
