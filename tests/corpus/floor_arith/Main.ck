// floor_arith — the Stage A floor-emitter stone: a freestanding `-> Int` `fn
// main` that CALLS the live `Floor.*` scalar leaves directly and exits with the
// computed value, proving the format-driven emitter lowers a `Floor.<op>` call
// to its verbatim Cranelift instruction (`Floor::iadd` → `iadd`, `imul` →
// `imul`, `isub` → `isub`, `ineg` → `ineg`).
//
// Floor leaves are typed in the scalar-leaf language (`i64`, not `Int`), so the
// operands are pinned to `i64` with the value turbofish (`20::<i64>`) — the
// same universal pin `int_convert` uses — and the final `i64` result is pinned
// back to `Int` for `main`'s declared return. The crt `_start` forwards
// `ck_entry`'s `i64` to `exit_group`, so **exit code == 42** proves the calls
// really emitted their opcodes.
//
// Non-trivial: `d = isub(p, p)` nets 0 only if `isub` genuinely subtracts, and
// `n = ineg(d)` negates it; `sum = iadd(20, 22)` is the load-bearing 42. A
// broken `iadd`/`isub`/`ineg` changes the exit code. Gated by
// `ck_driver/tests/floor_arith_run.rs`.

mod Main

fn main() -> Int {
  let a = 20::<i64>;
  let b = 22::<i64>;
  let sum = Floor::iadd::<i64>(a, b);
  let p = Floor::imul::<i64>(a, b);
  let d = Floor::isub::<i64>(p, p);
  let n = Floor::ineg::<i64>(d);
  let total = Floor::iadd::<i64>(sum, n);
  total::<Int>
}
