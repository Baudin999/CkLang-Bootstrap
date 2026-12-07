---
kind: information
subjects: [tooling-and-tests, proofs-and-safety]
named-by: user
born: 2026-12-07
session: b3a2dfd8-8edb-4e20-bd50-d138c4a8d989
---
# Every test fn is a root entry, and ckc test runs them all

A `test fn` is a root entry, as `main` is for `ckc run`. An application may hold many, and each is a root entry of its
own with its own run, so one program runs several tests over the same code. `ckc test <path>` runs every `test fn`
under the path, whether that is a corpus program's folder or a `.cktest` file.

A `test fn` asserts with `Assert::that(condition)`, the operation of the `Assert` effect. A failed assert crashes, as
`asserts-crash` says, and nothing traps it; because each test is its own run, the crash ends only that test, and the
next one runs. A test fails when its run crashes for any reason.

A `.cktest` whose program runs holds a `test fn` that calls the program's `main`, and its expectations are the verdict
of that run: `crashes: 101` says the run must crash. A `.cktest` that only checks, pinning refusals, warnings or HIR,
runs nothing and needs no `test fn`.

## Why
In the user's words: "CkLang is a language with testing at the root", and "without tests, we cannot see if it works".

## Edges
- refines -> assert-effect-needs-eq
- refines -> asserts-crash
- refines -> cktest-format
- refines -> tests-are-real-programs
