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
| f64 end to end to SSE2; inspector `f64 @off` parts bit for bit; an int literal is an int (`2::<f64>` or `2.`); E0801 lossy into or out of a float, E0802 a fraction with no float slot | 960a8233 |
| A cktest states every bit `main` returns, `returns: <n>` read at the crt label `ck_exit`, or `crashes: 101` / `102`; `runs:` is gone; `main` returns Int only, E0799 | 1dda1e0a, b480683b |
| A lambda reads its function's `Fn` parameter; E0779 is gone and tomir refuses nothing | 46b8d302, a7d1b9fe |
| Generic records `record Pair<A, B>` on one path with data; a value parameter on a type is refused where declared, E0803 | ee35cb84, 4f16a48d |
| Memory coverage: frame lines for `rec<N>` and loops, eight width tests (field, element, stack parameter, return); a signed quotient bounded by its divisor nearest 0 | 41b66d8f, c18a172f, 6b1fec4d |
| f32 end to end; one float format owner in foundation; literals read straight into their format; inspector `f32 @off` | fc0d9695, 8751d74e |

## In flight when this was written

Check each branch with `git worktree list` and `git log` before resuming; agents do not survive the shutdown.

- **Unions `A or B`**, branch `worktree-agent-ac4f11c26cce212ab`, commit 8cfb6c79, rebased on 4f16a48d, validator approved, gate green 732 of 757. NOT landed: it waits for the owner on how the Unit value is written. As built, an empty block answers Unit (`else { }`); the open agent recommends a bare `Unit`, like `None`. If the owner accepts as built: rebase onto `more-ir`, gate, fast-forward. If a bare `Unit`: back to a builder first. Its codes: E0800 no side, E0804 side twice, E0805 side holding a type parameter.
- **Proofs for warnings no run can trigger**, branch `worktree-agent-aa7d262ebf6977aaf`, commit 3a6856d2, in review: bounded loop counters, narrowing kept across nested loop heads, signed quotients by a constant. 86 false warnings gone. Memory coverage landed its own quotient rule first; this branch's rule, quotients of the operands' ends per divisor sign, is tighter and should replace it, keeping one.

Taken error codes: E0792 to E0799, E0801 to E0803, E0908; the union branch claims E0800, E0804, E0805.

## Owner decisions today, beyond the graph

- Foundations first: all value types, control flow, memory inspection in tests. Effects and output come after.
- `main` returns Int, its exit code; every other return type is refused.
- An int literal is an int, a float literal is a float; `2.` is a float literal; `2 / 23` is integer division.
- Unions: a type anywhere a type goes; the set of its sides; duplicates refused; nested unions flatten; a smaller union into a larger only by `::<T>`.
- Asserts log and crash on purpose (node `asserts-crash`).
- Arithmetic: warning now, compile error once trapping is built (node `no-runtime-raise`).

## Waiting on the owner

- How the Unit value is written: an empty block, or a bare `Unit`. Blocks the union landing.
- Confirm: a lambda's instance is built in the checker's call graph, not a MIR pass, as the smallest step; a MIR monomorphisation pass is its own task.
- Stage and land the corrected `no-runtime-raise` node: its proven example must test both ends, `(a > -1000 && a < 1000) && (b > -1000 && b < 1000)`; the full text was shown in the conversation.
- Forget the stale node `ckc-not-lowered-e0779`.
- `2.foo` reads as a member access on the integer 2: right or not.
- The error-node sweep's remaining dualities: `effect-before-arrow` and `signature-reads-like-a-story` use `Panic`/`throw`; the trap's catch-all arm against "a closed type has no `_`"; actor crash nodes (`inbox-overflow-crashes`, `flush-propagates`) against `defer` and the no-untrapped-error rule; no node yet for `defer` or the `Error` trait; `ckc-raisekind-shared` is stale (RaiseKind lives in foundation).
- `no-green-list` still says a failing test goes to parked; its rewrite needs the owner's why.
- `ckc check` does not lower, so the IDE sees no warnings and no E0907.
- The 462 parked tests in `tests/cktest_parked` still say `runs:`; each converts when ported.

## Next tasks, in order

1. Land the two in-flight branches above.
2. Integer `::<T>` still narrows with a run-time check, against `lossy-is-named`: the narrowing needs a named conversion; its name is the owner's call.
3. Char literals, `Decimal<N>`, then trap/raise/defer and effects/output with the owner.
4. Monomorphisation as a MIR pass of its own, out of the checker's call graph and `MirBuilder`.
5. Small gaps found today: `Pair<u8, Int> { … }` with written type arguments does not parse; "declares the type parameter twice" has no code; a record literal with an unknown field reports twice; a Unit parameter is passed as an address; stack-parameter frame lines depend on today's register allocator and need re-deriving when live ranges come.

## Lessons

- Validators sometimes find git on the primary refused at first; resuming them to retry in the brief's landing form has always worked.
- Parallel builders pick the same new error codes; tell each validator which codes are taken.
- A heredoc that names a source file path or language extension is blocked by the developer gate; write the handoff without them.
- Leftover worktrees under `.claude/worktrees` need the owner's cleanup: 21 idle unlocked ones plus `.worktrees/merge-stage`, and every builder worktree of today, locked by the session pid 934477, each already landed.
