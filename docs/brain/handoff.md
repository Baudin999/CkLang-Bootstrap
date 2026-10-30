# Handoff, 2026-10-30 evening

The open agent's state for the next session on CkLang-Bootstrap, branch `more-ir`.

## Landed on more-ir today, each validated, gate green

| What | Commits |
|---|---|
| ErrorSink keeps every distinct error at a span; the operator test built on a made-up stdlib is gone; stale prose fixed | 15f14b36, 4f0a57f1 |
| Overflow has one owner: every integer operation carries its check in MIR | 827acf02 |
| Size = u16 enforced (E0792); layout never crashes, refuses past the target's reach (E0908); sieve is segmented | 13b0e92c, ebff61a2 |
| Divide by zero and shift past the width checked in MIR; the emitter decides no raise | db487b86, 651e4f39 |
| Bool: the proofs know 0..1 everywhere, match over Bool names true and false, E0793 refuses a catch-all | 9544f792, ba533c5a |
| Aggregate coercion: String<5> into String<32>, List<Int,4> into List<Int,8>; own-type coercion is the value; E0794 NoCapacity | 6624bc19, 9c888b65, dec38259 |
| `type` and `newtype Name = T` in programs; a newtype has no operators until it declares an impl; E0798 a type made of itself | 30655506 |
| Arithmetic the proofs cannot prove warns (E0795 overflow, E0796 divisor, E0797 shift); the program still crashes at run time; cktests list `# warnings` exactly | 754d4438 |

## In flight when this was written

Check each branch's state with `git worktree list` and `git log` before resuming; agents do not survive the shutdown.

- **Full-width result check**, branch `worktree-agent-a7b4326f07cf071bb`: `runs:` becomes `returns: i64 N` (the inspector reads main's whole result at the crt's `ck_exit`) or `crashes: 101|102`. Validator approved the mechanism, then the owner decided main returns Int only, sent back as a finding: the checker refuses a main of any other type with a code, and the u64/i8/Bool mains go back to Int.
- **f64**, branch `worktree-agent-a3899c7a3a5e31072`: f64 end to end to SSE2, inspector `f64 @off` parts bit for bit. Round 1 findings sent: free error codes (E0794/E0795 collide), emitter decides xmm save homes (belongs in LIR), an unreachable E0779 path, a duplicate helper, `# warnings` sections. Owner rules: an int literal is an int, a float literal is a float: `let x: f64 = 2` is refused, write `2::<f64>` or `2.`; `2.` lexes as a float; `2 / 23` is integer division.
- **Proofs for warnings no run can trigger**, building: a counter in a bounded loop, narrowing kept across a nested loop head, a signed quotient by a constant of magnitude 2 or more.
- **Unions `A or B`**, building, branch name in `git worktree list`. Owner answers: a union is a type written anywhere a type goes; it is the set of its sides (order irrelevant); a duplicate side is refused; nested unions flatten; a smaller union goes into a larger only through `::<T>`; per-side widening later; a match names every side by type, `_` refused with E0793.

## Owner decisions today, beyond the graph

- Foundations first: all value types, control flow, memory inspection in tests. Effects and output come after.
- `main` returns Int, its exit code; every other return type is refused.
- Asserts log and crash on purpose (node `asserts-crash`).
- Arithmetic: warning now, compile error once trapping is built (node `no-runtime-raise`).

## Waiting on the owner

- Stage and land the corrected `no-runtime-raise` node: its proven example must test both ends, `(a > -1000 && a < 1000) && (b > -1000 && b < 1000)`; the full text was shown in the conversation.
- The error-node sweep's remaining dualities: `effect-before-arrow` and `signature-reads-like-a-story` use `Panic`/`throw`; the trap's catch-all arm against "a closed type has no `_`"; actor crash nodes (`inbox-overflow-crashes`, `flush-propagates`) against `defer` and the no-untrapped-error rule; no node yet for `defer` or the `Error` trait; `ckc-raisekind-shared` is stale (RaiseKind lives in foundation).
- `no-green-list` still says a failing test goes to parked; its rewrite needs the owner's why.
- `ckc check` does not lower, so the IDE sees no warnings and no E0907.

## Next tasks, in order

1. Land the four in-flight branches above.
2. Memory coverage: `rec` tests have no frame lines; i8, u32, u64 have few. Fill with frame lines.
3. f32, after f64 lands.
4. Integer `::<T>` still narrows with a run-time check, against `lossy-is-named`: the narrowing needs a named conversion; its name is the owner's call.
5. `Decimal<N>`, then trap/raise/defer and effects/output with the owner.

## Lessons

- Validators sometimes find git on the primary refused at first; resuming them to retry in the brief's landing form has always worked.
- Parallel builders pick the same new error codes; tell each validator which codes are taken.
- Leftover worktrees under `.claude/worktrees` need the owner's cleanup; several are locked by dead agent pids.
