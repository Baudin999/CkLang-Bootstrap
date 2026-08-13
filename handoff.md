# handoff.md — position of record (OVERWRITE every update, never append)

Updated: 2026-08-13 · branch: wip_v2 · tip: 051ddc10+ · TWO slices in flight.
Read first: CLAUDE.md · ACTIVE plans (grammar, sizes, determinism, call_stack;
phaseout QUEUED) · questions.md (#1–32 ALL RULED, acks inline) · cpu_broken.md.

## Position
- plan_grammar: Stages 1+1b+revision LANDED. M20 ratcheted 14→64
  (ml_othello's 8x8 board literal), list_lit max 32→128 (196bbe4a). Next:
  Stage 2 — UNGATED, largest slice, runs ALONE.
- plan_sizes: S0 + S1a LANDED (494dcd0c). S1b/1c next. #10/#11/#12 markers
  flipped; §1.4 scope-split still [PROPOSED] (STACK-gated, #8).
- plan_determinism: U0 LANDED; inventory now 33 apps / 425 components
  (ml_othello adds 29, all body-did-not-lower; zero new bare-String).
  U1-pre IN FLIGHT (see below). DET-2 door RULED: E0760+ check → 0 → hard.
- plan_call_stack: nine [PROPOSED] await owner.
- TESTING (owner priority): 1, 2, 3a, 3c-i, DI-at-check, 3c-ii, tick-drain
  MERGED. 3b STOPPED honest → #30-32 RULED (de939c10): the chain is
  effect graph (ck_effects, own slice) → 3b-general (Program.ck instance +
  config Effect <- Provider, zero test shims) → LC8 (call_indirect carries
  its true signature; producer-side, IndirectSig ready) → 3d (waits for
  LC8, says so in its gate line). Effect-graph IN FLIGHT (see below).
  entry: axis LANDED (051ddc10, gate green rot#3): entry: test routes to
  the test observer, orthogonal; tests: implies it; redundant spelling
  refused. CONDEMNED_COMPOUNDS still 4 (3d's).
- Corpus: ml_othello merged (c9c4af5d, owner's app) + repair: M20 ratchet,
  sizes pin, inventory rows (15d35d3c). Gate green.
- Values: fit-or-error + Coerce refinement RULED; #29 RULED symmetric
  (enforced after 3d; no new partial loads meanwhile). Coerce design pass
  queued.
- Infra: gate ONLY via test-rotate.sh · all other builds/probes via
  rotate-exec.sh (--serial for single-threaded) · C10 heat traced to the
  RESIDENT desktop/container stack (Hyprland, containerd — container runs
  funnel through containerd, sticky on C10), NOT our masks; E-core
  affinity drop-in for docker/containerd offered to owner, undecided.

## In flight (Opus agents, MANUALLY seeded worktrees)
- .worktrees/slice-u1pre (base b4881e94, PRE-ml_othello): walk_nominal
  reads String<N>. AT MERGE: re-bless unbounded_inventory + moved pins ON
  THE MERGED TREE (its tree lacks ml_othello) before gating.
- .worktrees/slice-effect-graph (base 15d35d3c): fill ck_effects stub —
  fixpoint over user_callees, transitive-incursion reachability; NO
  enforcement; cells for what the graph answers;
  effect_row_is_not_checked_yet moves in E0413's slice, not this one.
At merge: capability counts → tree truth (now 350).

## Next (after in-flight merges)
1. 3b-general (needs effect graph) · LC8 · then 3d (ratchet 4 → 0).
2. U1 proper (E0760+ over the residual inventory) · sizes S1b/1c.
3. E0413 slice (consumes the graph) · .ckh-headers (#19) · Coerce design
   pass · #29 re-check post-3d · grammar Stage 2 (ALONE).

## Open owner decisions
- questions.md #1–32 all ruled. OPEN elsewhere: plan_call_stack nine
  [PROPOSED] · effect-rows two [PROPOSED] (generated-rows relevant to the
  in-flight graph slice) · C10 affinity drop-in (yes/no) · machine items
  (offline-core16.service install · BIOS · RMA).

## Gates & invariants
- Full gate GREEN at 051ddc10 (rot#3, excluded core 12, exit 0).
- CELL_COUNT 350 · BROKEN 39 · UNMARKED 149 — recount from tree at every
  merge; conflicts resolve to tree truth (was 331 this morning).
- Workflow: ORCHESTRATOR delegates (prompt.md); never implements slices.
- Hard-won laws: agents verify base FIRST · NEVER Agent-tool auto worktree
  isolation · one build at a time (pgrep wait-loop) · rotate-exec.sh on
  every cargo/probe · NEVER pipe a gate through tail (exit code lies —
  bitten once) · agents STOP at honest boundaries — accept as results.
