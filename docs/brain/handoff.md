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
| f64 end to end to SSE2; inspector `f64 @off` parts bit for bit; an int literal is an int (`2::<f64>` or `2.`); E0801 lossy into or out of f64, E0802 a fraction with no float slot | 960a8233 |
| A cktest states every bit `main` returns, `returns: <n>` read at the crt label `ck_exit`, or `crashes: 101` / `102`; `runs:` is gone; `main` returns Int only, E0799 | 1dda1e0a, b480683b |

## In flight when this was written

Check each branch with `git worktree list` and `git log` before resuming; agents do not survive the shutdown.

- **Proofs for warnings no run can trigger**, branch `worktree-agent-aa7d262ebf6977aaf`, commit 3a6856d2, in review: a counter in a bounded loop, narrowing kept across a nested loop head, a signed quotient by a constant of magnitude 2 or more. 86 false warnings gone. The validator was told to attack soundness, including one removed list bounds check in the sieve. Its tests must move from `runs:` to `returns:`.
- **Unions `A or B`**, branch `worktree-agent-ac4f11c26cce212ab`, building. Owner answers: a union is a type written anywhere a type goes; it is the set of its sides; a duplicate side is refused; nested unions flatten; a smaller union goes into a larger only through `::<T>`; per-side widening later; a match names every side by type, `_` refused with E0793.
- **Generic records** `record Pair<A, B>`, branch `worktree-agent-a46c739c7160ac9fa`, building.
- **A lambda reading a `Fn` parameter**, removing the E0779 divergence CLAUDE.md lists, building; branch in `git worktree list`.
- **f32**, building, on the f64 path; lossless coercions only (f32 into f64, i8/u8/i16/u16 into f32).
- **Memory coverage**, building: frame lines for `rec` tests, and every integer width as a field, a list element, a stack parameter and a return.

Every in-flight branch picks new error codes: check which codes `more-ir` holds before landing. Taken today: E0792 to E0799, E0801, E0802, E0908.

## Owner decisions today, beyond the graph

- Foundations first: all value types, control flow, memory inspection in tests. Effects and output come after.
- `main` returns Int, its exit code; every other return type is refused.
- An int literal is an int, a float literal is a float; `2.` is a float literal; `2 / 23` is integer division.
- Asserts log and crash on purpose (node `asserts-crash`).
- Arithmetic: warning now, compile error once trapping is built (node `no-runtime-raise`).

## Waiting on the owner

- Stage and land the corrected `no-runtime-raise` node: its proven example must test both ends, `(a > -1000 && a < 1000) && (b > -1000 && b < 1000)`; the full text was shown in the conversation.
- `2.foo` reads as a member access on the integer 2: right or not.
- The error-node sweep's remaining dualities: `effect-before-arrow` and `signature-reads-like-a-story` use `Panic`/`throw`; the trap's catch-all arm against "a closed type has no `_`"; actor crash nodes (`inbox-overflow-crashes`, `flush-propagates`) against `defer` and the no-untrapped-error rule; no node yet for `defer` or the `Error` trait; `ckc-raisekind-shared` is stale (RaiseKind lives in foundation).
- `no-green-list` still says a failing test goes to parked; its rewrite needs the owner's why.
- `ckc check` does not lower, so the IDE sees no warnings and no E0907.
- The 462 parked tests in `tests/cktest_parked` still say `runs:`; each converts when ported.

## Next tasks, in order

1. Land the in-flight branches above.
2. Integer `::<T>` still narrows with a run-time check, against `lossy-is-named`: the narrowing needs a named conversion; its name is the owner's call.
3. Char literals, `Decimal<N>`, then trap/raise/defer and effects/output with the owner.

## Lessons

- Validators sometimes find git on the primary refused at first; resuming them to retry in the brief's landing form has always worked.
- Parallel builders pick the same new error codes; tell each validator which codes are taken.
- Leftover worktrees under `.claude/worktrees` need the owner's cleanup; 21 idle unlocked ones plus `.worktrees/merge-stage`, and several locked by the live session pid 934477.
