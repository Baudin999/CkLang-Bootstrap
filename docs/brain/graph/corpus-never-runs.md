---
kind: information
subjects: [tooling-and-tests, corpus, gate-time-budget, book]
named-by: user
born: 2026-12-10
session: 875b9e7c-64bd-4d1d-8c15-74743fe9a4e8
---
# The corpus compiles clean and its tests run in the gate; its mains never run there

scripts/test.sh runs cktest files and the corpus programs' `test fn`s, and compiles every corpus program clean. It
never runs a corpus program's main. The corpus is in the book as examples, and those need no console input, so they run
when an agent works on the book, through the book's own tooling. A corpus program pins no `// prints:` or `// returns:`:
what it prints lives in the book's output blocks, and what it must do lives in its tests.

## Why
In the user's words: "The corpus are example implementations, for example a prime sieve running for 5 seconds is not
something we want in every test run."

## Edges
- refines -> corpus-rule
- relates-to -> corpus-keeps-true-warning
- relates-to -> three-test-kinds
- relates-to -> test-fn-root-entry
