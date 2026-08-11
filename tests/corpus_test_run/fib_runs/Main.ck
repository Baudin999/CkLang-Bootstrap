// fib_runs — the MA1.3 recursion-EXECUTION stone (plan row 14a item (2),
// pulled from snake.md Rung 1): FS5.2 built `rec<N>`'s parse, check, and
// stack-frame SIZING (E0901 missing-depth / E0902 non-recursive-rec; the
// arena analysis reserves N+1 frames) — this stone proves a recursive fn
// EXECUTES: the classic two-branch match + double self-call, exit =
// fib(10) = 55. "Plausibly a gate, not a feature" — and so it was: the
// S1 user-fn discovery is cycle-safe on the self-call (a recursive callee
// is discovered once, never looping the fixpoint), and the compiled calls
// are ordinary Cranelift `call`s to the fn's own symbol.
//
// The declared `rec<10>` depth is COMPILE-TIME machinery only (sizing +
// the E0901 family): runtime depth-overflow enforcement is FS9's deferred
// StackOverflow raise — deliberately asymmetric with `while<N>`, whose
// bound IS runtime-enforced (MA1.2; the asymmetry is declared in the
// FS5.2 row / arenas.md, not hidden here). fib(10) recurses 9 deep from
// the entry call, inside the declared bound.
//
// NOT the full `fibonacci` corpus app (a Log-effect app with doc prose) —
// this is the lean freestanding `-> Int` gate shape (`while_bound`'s).
// Gated by `ck_driver/tests/fib_runs_run.rs`.

mod Main

fn rec<10> fib(n: Int) -> Int {
  match n < 2 {
    true  -> n
    false -> fib(n - 1) + fib(n - 2)
  }
}

fn main() -> Int {
  fib(10)
}
