# Run — ttt_selfplay

Carried over from the retired `ttt_selfplay_run.rs`, which asserted this by hand.

The **`ttt_selfplay` gate** — the 100%-SELF-PLAY tic-tac-toe stone: an agent
learns game-theoretically OPTIMAL play from its own games via deterministic
integer tabular negamax Q-learning (alpha = 1, gamma = 1), with NO oracle in
the learning loop. The retrograde solver is the evaluation JUDGE ONLY — it
grades the learned policy and drives the perfect audit opponent, never a
Q-update (the oracle firewall). The explorer is EXPLORING STARTS: every
reachable (state, move) pair roots one self-play game each sweep (ascending
code/cell, greedy continuation, backward negamax) — 5 sweeps = 80835 games.

The stone (`corpus/ttt_selfplay`) carries the SP-1..SP-6 proof as a
first-failure-wins exit chain in `Main.ck`: convergence (outcome-optimal on
all 4520 reachable states), never-loses (draws vs perfect, 0 avoidable
losses), beats-random (0 losses over 20000 games), determinism (two training
runs byte-identical + fixed FNV hashes), closed cost (221047 updates == plies,
sweep curve 4015,4427,4506,4520,4520), and the value law (every Q entry in
{-1,0,+1}) — all held -> **exit 42**. This gate asserts that exit, the
freestanding sibling-gate properties, and the exact 17-word `selfplay.results`
(byte-comparable across invocations — the DV proof a float pipeline cannot
give). The whole run (5+5 self-play sweeps + the audits) is compiled Cranelift
integer work over ~3.3 MB of mmap'd region, ~1 s of container CPU.

Docker + host binutils are hard requirements, so this is not `#[ignore]`d; a
process-unique work name plus a `Drop` guard keep it parallel-safe.

```run
exit: 42
```
