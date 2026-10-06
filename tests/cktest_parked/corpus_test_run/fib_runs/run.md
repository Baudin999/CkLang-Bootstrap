# Run — fib_runs

Carried over from the retired `fib_runs_run.rs`, which asserted this by hand.

The **MA1.3 recursion-EXECUTION** gate (`plan.md` row 14a item (2),
`plan_snake.md` Rung 1's `fib_runs` stone): FS5.2 built `rec<N>`'s parse /
check / stack-frame sizing; this proves a recursive fn EXECUTES — the
S1 user-fn discovery is cycle-safe on the self-call, and the compiled
double self-call is an ordinary Cranelift `call` to the fn's own
symbol. The declared depth stays COMPILE-TIME machinery (sizing +
E0901/E0902); runtime depth-overflow enforcement is FS9's deferred
`StackOverflow` raise — the declared `while<N>`-enforces-vs-`rec<N>`
asymmetry, not overclaimed here.

One fixture, exiting **55**:

- `fib_runs` — `fn rec<10> fib(n)` (the two-branch match + double
self-call), `main` exits `fib(10)` = 55.

Freestanding "Done when" properties mirror `while_bound_run.rs`: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host
binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 55
```
