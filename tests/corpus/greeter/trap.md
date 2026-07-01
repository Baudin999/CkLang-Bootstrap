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

**Greeter is now runnable AND its `test fn` passes end-to-end (E5 — Phase 2 DoD).**
As of slice S2, `ckc run tests/corpus/greeter` prints exactly `Hi, world`. As of
slice **E5**, `ckc test tests/corpus/greeter` runs the app's one `test fn`
(`greet_uses_the_name`) and it **passes**: `greet("Vincent")` calls
`Log::info("Hi, " + name)`, which dispatches to the bundled `Log` mock's
`fn info(msg)` (the effect-call argument threaded into `msg` — parameterised mock
ops), appending a `LogLine { level: Info, message: "Hi, Vincent" }` record to the
mock's owned `List<LogLine>`; the test then reads both record fields back off the
region list (`l.entries[0].message` / `.level`) and both asserts reconcile as
passed. Two runtime `#[test]`s assert this against the real corpus app:
`greeter_concat_run::greeter_concats_literal_and_argument_and_prints` (the S2 run
path) and **`greeter_test_run::greeter_uses_the_name_passes_under_ckc_test`** (the
E5 `ckc test` path — `TestPassed { "greet_uses_the_name" }` plus both passing
`AssertEvaluated` hints).

This trap.md is nonetheless retained (empty ```trap block = "front-end checked,
currently clean") as a shared bookkeeping item: formally *deleting* it is coupled
to the same helloWorld trap.md retirement (`current-state.md` §6), because a
deleted trap.md flips the app to "clean" under `runtime_coverage_is_exhaustive`,
which then demands a `RUNTIME_TESTED` entry. That deletion + `RUNTIME_TESTED`
wiring stays the separate helloWorld-coupled bookkeeping slice; until then the
empty block keeps the corpus harness's strict reconciliation green while the two
runtime tests above are the real S2 + E5 gates.

```trap
```
