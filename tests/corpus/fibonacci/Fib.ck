// Fib — the bodies for the two functions declared in Fib.ckh.
//
// The shape to read for is *recursion*, in its two canonical forms, and the
// boolean-`match` conditional the corpus uses in place of an `if`-expression
// (the same `match n == 0 { true -> … false -> … }` value form calc/Calc.ck uses
// for its division-by-zero check — docs/syntax.md · "match").
//
// Every construct is traceable to the design docs (cited inline); this file
// invents nothing. It is reference material, not a parser fixture.

mod Fib

// --- The naive definition -------------------------------------------------
//
// The textbook recurrence, transcribed. The guard `n <= 1` covers *both* base
// cases at once — `fib(0)` returns `0` and `fib(1)` returns `1`, because the
// `true ->` arm yields `n` unchanged. Only the `false ->` arm runs the two
// recursive calls, and it runs only when `n >= 2`, so `n - 1` and `n - 2` are
// `Int` subtractions on a value already known to be at least two — an unsigned
// decrement never underflows here (docs/stdlib/type_primitives.md · unsigned
// integers). `<=` is a value-algebra comparison producing a `Bool`, matched
// `true`/`false` ([[project_type_vs_value_operators]]); `+` is `Int` addition.
//
// `fib` calls itself twice: it is a self-cycle in the call graph, the exponential
// tree recursion that motivates the recursion-bound rule ([[project_recursion_
// bounds]]). The depth annotation the rule mandates is omitted while its spelling
// is open (docs/impl/runtime/R3-calls-recursion.md · "the recursion-bound
// spelling is the only blocker"), exactly as route/Parser.ck and calc/Calc.ck
// omit theirs.
fn rec<100> fib(n: Int) -> Int {
  match n <= 1 {
    true  -> n
    false -> fib(n - 1) + fib(n - 2)
  }
}

// --- The linear form: seed and delegate -----------------------------------
//
// `fib_linear` is not itself recursive — it seeds the accumulator pair with the
// first two Fibonacci numbers (`a = 0 = fib(0)`, `b = 1 = fib(1)`) and hands off
// to `fib_acc`. Keeping the seeding here lets callers write `fib_linear(n)` with
// the same one-argument shape as `fib`, while the extra accumulator arguments
// stay a private detail of this module (they are not in the header).
fn fib_linear(n: Int) -> Int {
  fib_acc(n, 0, 1)
}

// --- The linear form: the tail-recursive worker ---------------------------
//
// One step per call: `a` and `b` hold two adjacent Fibonacci numbers, and each
// step slides the window forward — the new pair is `(b, a + b)` — while counting
// `remaining` down to zero. When `remaining == 0`, `a` is the answer. The single
// self-call sits in tail position (it is the arm's whole value), so the call
// depth is exactly `n`, not the exponential call *count* of `fib`.
//
// `fib_acc` is a self-cycle too, so it is the second function that carries a
// depth bound once the spelling lands (omitted for now, as above). It is private:
// declared only here, absent from Fib.ckh, so it is not part of the module's
// public surface (docs/modules.md · a `.ck` body may hold helpers the `.ckh` does
// not export). The guard `remaining == 0` is what keeps `remaining - 1` from
// underflowing `Int`, the same discipline as `fib`'s `n <= 1`.
fn rec<100> fib_acc(remaining: Int, a: Int, b: Int) -> Int {
  match remaining == 0 {
    true  -> a
    false -> fib_acc(remaining - 1, b, a + b)
  }
}
