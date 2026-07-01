# Traps — greeter

Declared gap between this app (full intended CkLang) and today's unfinished
front-end. One `### <File>` heading per module file; each `​```trap` block uses
the `.cktest` `# trap` grammar (`E####: line, col`, 1-based, column in Unicode
scalars). Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`) — a trap that stops firing (`unfired`) or a
diagnostic with no trap (`untrapped`) fails the build. Ratchet down as the
compiler grows; an empty block means "checked, currently clean".

### Main.ck

**Front-end clean.** With the corpus harness reconciling through the project
closure (app + injected stdlib), every reference resolves: `Log::info` to the
`Log` capability's effect operation, and `Log::LogLevel::Info` to the
module-qualified stdlib variant. The empty block records "checked, currently
clean".

**Greeter is now runnable.** As of slice S2, `ckc run tests/corpus/greeter`
compiles and runs the app in the container and prints exactly `Hi, world`:
`greet(name)`'s `"Hi, " + name` lowers to the interim host allocator
(`ck_rt_alloc`) plus two `memcpy`s, and the concatenated `(ptr, len)` flows to
the `Log` leaf. The runtime `#[test]`
`greeter_concat_run::greeter_concats_literal_and_argument_and_prints` asserts
that output and the clean three-event `Main` lifecycle against the real corpus
app — the formal gate this file used to stand in for.

This trap.md is nonetheless retained (empty ```trap block = "front-end checked,
currently clean") as a shared bookkeeping item: formally *deleting* it is coupled
to the same helloWorld trap.md retirement (`current-state.md` §6), because a
deleted trap.md flips the app to "clean" under `runtime_coverage_is_exhaustive`,
which then demands a `RUNTIME_TESTED` entry. That deletion + `RUNTIME_TESTED`
wiring is the separate bookkeeping slice; until then the empty block keeps the
corpus harness's strict reconciliation green while the runtime test above is the
real S2 gate.

```trap
```
