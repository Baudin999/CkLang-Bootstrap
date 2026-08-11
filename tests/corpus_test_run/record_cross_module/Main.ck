// record_cross_module — the L1 cross-module stone (root cause B): a `record`
// declared in a FOREIGN module (`Helper`) crosses the module boundary BY VALUE
// in both directions — `Helper::mk(42)` returns an `HRec` (a record RETURN
// crossing out of a foreign module), and `Helper::proj` takes it by value and
// projects `r.a` (a projection off a record in a foreign-module fn). Before L1
// the cross-module lowering path used an EMPTY record-ABI table, so a foreign
// record neither crossed nor projected; L1 threads the real table through.
//
// Discriminating: `proj(mk(42))` must be 42, checked in a `match` — a broken
// crossing flips it to the distinct non-42 exit 1.
//
// Gated by `ck_driver/tests/record_cross_module_run.rs` (asserts freestanding).

mod Main

fn main() -> Int {
  match Helper::proj(Helper::mk(42)) == 42 {
    true -> 42
    false -> 1
  }
}
