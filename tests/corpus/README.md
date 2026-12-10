# Corpus

The canonical CkLang programs, such as the prime sieve and the ML library. They are our documentation.

A program lives here only when `ckc check` passes on it with this compiler, with no warning, and it reads as idiomatic
CkLang: no allocations, nothing clever, easy to read. Every arithmetic that may not fit is proven, or says what it means
at its edge: `T::wrap`, `T::clamp` or `T::checked`. The gate fails on a warning of a corpus program, unless
`scripts/corpus-warnings.allow` lists it with the gap in the compiler that leaves it.

Each module but `Main` has a header, its `.ckh` file, which is its public surface: it declares once each const, type,
trait and effect another module may reach, by its path or bare, and each public function by its signature alone. What
a header names is public too. The `.ck` file holds the bodies and the module's own items. `Main` has no header, so it
exposes nothing.

A program pins nothing about its run. Its `test fn`s say what it must do. `scripts/test.sh` compiles each program once
with `ckc test`, which runs every `test fn`, holds its HIR to the invariants and links its main. The gate never runs
the main: a program here is an example implementation, and a prime sieve that runs for seconds does not belong in
every gate. What a program prints lives in the book's `output` blocks of its listing in `book/listings/17-examples`.
`scripts/book-run.sh` runs each program the book shows a run of and holds its stdout to the block. An agent that works
on the book runs it.

Programs written for the old compiler wait in `tests/corpus_parked` until they qualify.
