# Corpus

The canonical CkLang programs, such as the prime sieve and the ML library. They are our documentation.

A program lives here only when `ckc check` passes on it with this compiler and it reads as idiomatic CkLang: no
allocations, nothing clever, easy to read.

Each module but `Main` has a header, its `.ckh` file, which is its public surface: it declares once each const, type,
trait and effect another module may reach, by its path or bare, and each public function by its signature alone. What
a header names is public too. The `.ck` file holds the bodies and the module's own items. `Main` has no header, so it
exposes nothing.

Its `Main.ck` pins the Int its main returns in one line, `// returns: <Int>`, after the comment that derives it from the
language's rules, never from a run. The gate runs the binary `ckc test` links of its main and holds its exit status to
the low 8 bits of that Int, the status exit_group keeps. It pins each line the run writes on stdout, in order, one line
`// prints: <line>` each, derived the same way, and the gate holds the run's stdout to exactly those lines, each ended
by a line break: a program that pins none writes nothing.

Programs written for the old compiler wait in `tests/corpus_parked` until they qualify.
