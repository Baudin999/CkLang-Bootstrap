# Traps — helloWorld

Declared gap between this app (full intended CkLang) and today's unfinished
front-end. One `### <File>` heading per module file; each `​```trap` block uses
the `.cktest` `# trap` grammar (`E####: line, col`, 1-based, column in Unicode
scalars). Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`) — a trap that stops firing (`unfired`) or a
diagnostic with no trap (`untrapped`) fails the build. Ratchet down as the
compiler grows; an empty block means "checked, currently clean".

### Main.ck

**Front-end clean.** The corpus harness reconciles through the project closure
(app + injected stdlib), so `Log::info` resolves to the `Log` capability's
effect operation. The empty block records "checked, currently clean".

Retained, not deleted, because the **run** path (`run_actor`, used by
`runtime_coverage_is_exhaustive`) is still single-file and does not inject the
stdlib, and the runtime cannot execute the `Log` effect yet — so the app cannot
be *run* clean. Deleting trap.md would mark it clean+runnable and demand a
runtime `#[test]` that cannot pass. Retire when the run path routes through the
closure and effect execution lands, at which point the runtime test ratchets up
to assert the clean lifecycle and the logged "hello, world" line.

```trap
```
