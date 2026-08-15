# plan_othello — the Othello ML track (ACTIVE)

> STATUS: ACTIVE — owner commission 2026-08-13 (ML side track; indexed in
> CLAUDE.md §6).

Owner commission, 2026-08-13. The track's question, in the owner's words:
*can the integer ML do transferred learning — learn the game, find the
diagonal representation by switching off neurons, and transfer that
knowledge?* This plan records what has LANDED, what the owner RULED, and the
exact next step, so tomorrow's session continues instead of re-deriving.

---

## 1 · LANDED (merged to wip_v2, gate-green)

**`tests/corpus/ml_othello/`** — the constructed, provable base stone
(merge `c9c4af5d`, README commit `974978e8`). Othello rules + integer
square-value learner + diagonal-block transfer, **pure high-level CkLang, no
`Alloc`/`Floor`/`Region`** (owner directive). Front-end clean, zero
diagnostics, prose-only `trap.md`. Its seven transfer claims are closed-form
theorems (one-pass identity `L_S(k) = L_T(k−1)`, quarter law at k = 0 only,
negative control `9a² > 4a²`); every constant hand-verified. Its own README
explains the proof and reproduction. **It cannot execute**: nothing that
writes a bounded `List` reaches a binary today — `take ++ [v] ++ drop` is the
only list-write spelling and it is `codegen: Unsupported` even on
`List<Int, 4>`. Declared in its `trap.md`; owned by the capability cells.

**Four capability cells** landed with it (`2a753f5f`; CELL_COUNT now 348
after merging with the sibling slice's 344, BROKEN 42):
`list_concat_bound_narrows_through_a_let_slot` (BROKEN — the codegen gap
above) · `list_concat_bound_does_not_narrow_through_the_turbofish` (BROKEN,
E0722 — values.md rule 3 says `let`-slot and turbofish are ONE operation;
they are not) · `data_variant_does_not_lift_to_its_union_across_a_module`
(BROKEN, E0702+E0714) · `data_sum_composes_equals_has_no_equals_method`
(OPEN — is derive over a sum intended?). **The middle two are language-design
questions awaiting an owner ruling.**

Substrate facts probed this session: `tensor_train` and `tensor_compose` RUN
to exit 42 today — the floor tier executes; the no-floor tier does not.

## 2 · RULED (owner, 2026-08-13, this session)

1. **The constructed stone is not the goal.** Its representation is imposed
   (one-hot supervised probes of a known table; diagonal picked by
   `diag_index`). The owner asked for EMERGENT learning. A floor twin of the
   constructed experiment (`ml_othello_floor`) was started and then
   **superseded — do not build it**; its partial files were deleted.
2. **The real experiment is `ml_othello_selfplay`** (§3). "That the outcome
   is genuinely at risk is what I want to see."
3. **Claim discipline** (orchestrator, owner-endorsed by direction): the
   current result is *deterministic parameter-block transfer with provable
   effect on learning dynamics* — NOT "causal representation transfer" in the
   Othello-GPT/mech-interp sense. That name is earned only when the
   representation is DISCOVERED (ablation), not imposed. Write-ups must not
   cite Othello-GPT as if the constructed stone tested the linear
   representation hypothesis — it imposed what that work discovered.
4. **Hardware protection (standing, overrides everything):** the CPU has
   dead cores — kernel reports **8–9 OFFLINE**. Never include them in any
   taskset mask. Rotate small windows within 0-7,10-31. Container runs
   (self-play especially): `nice -n 19`, TWO cores, one run in flight,
   single-digit run counts. Design workloads slow-by-choice: fewer games /
   smaller H over more cores, always. "I do not mind if it takes longer."

## 3 · NEXT: `ml_othello_selfplay` — the commission

Floor substrate (must EXECUTE to exit 42). Four stages, none negotiable:

1. **Learn the game through self-play.** 64→H→1 integer net, exact integer
   backprop through the hidden layer (`tensor_xor` is the running precedent).
   The model is never shown the square-value table. Deterministic seeded
   inits via a fixed integer hash/LCG (no `Math.random` — does not exist).
2. **Find the diagonal by switching off neurons.** Deterministic battery of
   diagonal-critical vs row/column/corner-critical positions; per-unit
   ablation; the causal metric is an exact integer Δ (zero measurement
   noise). Define operationally what SMEARED (superposed) looks like.
3. **Transfer the discovered knowledge.** Transplant top diagonal-responsible
   unit rows into a fresh net; race vs scratch + controls (random-unit
   transplant, negated transplant — port ml_othello's negative-control
   discipline).
4. **Twin-run experiments.** (a) Replay: identical init+games → assert
   bit-identical weights. (b) **Universality**: K different inits, same
   protocol → EXACT permutation-aware weight-level comparison of what
   converged the same. The owner's "true representation" question; in ints
   the comparison is exact, not a similarity score.

**Honesty rails:** assertions pin determinism, mechanics and measured-once
integers only — NEVER the hoped-for outcome; the exit chain is green
whichever way the science falls. Nothing may smuggle the diagonal in (no
cooked init, no diagonal-flavored signal, no per-unit specialization tricks).
The design must ship a risk register: no-specialization, transfer-helps-
nothing, and zero-universality-agreement are all REPORTABLE findings, and an
informative failure is a success of the experiment.

**State:** design agent was started and KILLED on the owner's stop order
before producing `DESIGN_selfplay.md` — the design phase restarts from this
section tomorrow. Worktree ready and clean:
`.claude/worktrees/ml-othello-floor` (branch `worktree-ml-othello-floor`,
based on `97174223`; rebase onto wip_v2 HEAD before starting). Commission
details beyond this section live nowhere else — this file is the source.

**Procedure that worked (keep):** Opus design agent probes constructs through
the real `ckc` before asserting (scaled-down: hidden-layer backprop at 64→H,
self-play container runtime, region capacity, the observation channel
tensor_race uses) → orchestrator independently re-verifies the load-bearing
arithmetic → Opus implementation agent iterates to zero diagnostics AND
exit 42 → orchestrator validates (check + run + banned-construct sweep + code
review), commits on the worktree branch, runs corpus+capability gates, merges
only on the owner's word.

## 4 · Open owner rulings (carried)

1. Turbofish vs `let`-slot coercion (values.md rule 3 vs measured E0722) —
   which surface is wrong?
2. Cross-module variant lifting (E0714 in list literals) — bug or intent?
3. `composes Equals` on a `data` sum — meant to produce `equals`?
4. (Track-level, later) After ml_othello_selfplay: the dense-corpus stone and
   the located-feature transplant stone — the ladder toward causal
   representation transfer with exact interventions. Not commissioned yet.
