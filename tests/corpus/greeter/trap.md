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

This trap.md is retained, rather than deleted, for one reason: the **run** path
(`run_actor` / `run_test`, used by `runtime_coverage_is_exhaustive`) is still
single-file and does not inject the stdlib, so the app cannot be *run* yet — and
the runtime cannot execute its `Log` effect regardless. Deleting trap.md would
mark the app clean+runnable and demand a runtime `#[test]` that cannot pass.
Retire this file when the run path routes through the closure and effect
execution lands, at which point the runtime test asserts the clean lifecycle and
the logged greeting.

```trap
```
