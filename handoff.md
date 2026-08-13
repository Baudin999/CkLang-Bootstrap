# handoff.md — position of record (OVERWRITE every update, never append)

Updated: 2026-08-13 end of day · branch: wip_v2 · NOTHING in flight.
Read first: CLAUDE.md · ACTIVE plans · questions.md (#1–39 RULED, acks
inline; #40–41 OPEN — the two morning calls) · cpu_broken.md.
Owner plan: TOMORROW finish testing (3b commit 2 → 3d), rule #40/#41 to
close determinism, then grammar Stage 2 (ALONE) and sizes S1b/1c + 2–5.

## Position
- DETERMINISM: U0 · U1-pre (String<N> fold; 396→21) · (a1) cross-module
  edges (166447fb: 16 pins retracted false proofs — stacks grew, frames
  unmoved; ledger 50→263, documented legitimate) ALL LANDED. (a2) STOPPED
  at ruling condition (ii) — needs receive↔mailbox join + arena-root
  marker, STACK-embargoed (#40); measured NOT load-bearing for the door
  on today's corpus. (a3) door specced, E0760 plumbing ready, firing set
  MEASURED: 5 fn-main apps incl corpus/ml_othello → #41 (rec: per-app
  shrink-only carrier ratchet, the #13 staging as written). U2 arch rule
  queued after the door.
- TESTING: chain landed thru 3b COMMIT 1 (5f147f04: roster-position id
  law — registered-only, transient starts consume NO id, else silent
  wrong-instance DI). LANDED before it: effect graph (ck_effects — first
  consumer is E0413, NOT 3b) · LC8 (declared IndirectSig, one emit site)
  · Program.ck roster+boot (opt-in proven) · boot-entry (#34 closed,
  E0608 ratified #36, BROKEN 43→42) · entry: axis (#26). TOMORROW:
  3b COMMIT 2 = call surface (forwarders via the RegionSeat unlock —
  seats.rs arg-0 constraint AVOIDED, ck_step precedent; receiver_fns
  side-table per ActorProvides pattern; lowering-time c.sup insertion;
  E0504/E0505 + receive-less-provider refusals; boundary cell SPLITS by
  caller position, free-fn side becomes WORKS-refusal per #37b). Named
  unknowns: params_text name extraction · decoy sup value ("0::usize").
  THEN 3d: Assert actor (roster check/true/equal #4; `true` = one line in
  ck_parser name_slot.rs is_contextual_name_kw; Test::run kills the
  instance after reporting per #39), CONDEMNED_COMPOUNDS 4 → 0. #29
  re-check at 3d (likely moot).
- Sizes S0+S1a landed · grammar Stages 1+1b landed, M-table current.
- Live §1 debts (tracked): Supervisor registry capacity runtime raise
  (docs/actors.md Open) · E0901 recursion still per-page (cross-module
  cycles undetected — a1 scoped out, open) · receive-ful booted provider
  blocks exit BY LAW (#39: run owner kills; not a defect).

## Open owner decisions
- #40 (a2 gaps → plan_call_stack? rec yes) · #41 (door's corpus
  collision; rec (ii) per-app ratchet) · plan_call_stack nine [PROPOSED]
  · effect-rows two [PROPOSED] · machine: offline-core16 install · BIOS ·
  RMA · kcryptd workqueue mask (offered, un-run).

## Gates & invariants
- Night batch gate GREEN at 186d0df6 (test-rotate rotation #13, excluded
  core 38, exit 0) — boot-entry + 3b-commit-1 + (a1) verified together.
- CELL_COUNT 358 · BROKEN 42 · UNMARKED 149 — tree truth at every merge.
- TESTING POLICY (owner, core-wear): agents run TARGETED bins only;
  orchestrator runs ONE full test-rotate gate per merge batch; container
  sweeps only when pins move.
- Machine: gate ONLY via test-rotate.sh · everything else via
  rotate-exec.sh (--serial for single-threaded) · containerd/docker/
  claude sessions pinned to E-cores · one build at a time (pgrep loop).
- Hard-won laws: verify base FIRST · manual worktrees only (Agent-tool
  auto isolation seeds ~596 stale) · never pipe a gate through tail ·
  stdlib comment edits move the grammar M-table (site+value) · counts
  resolve to tree truth · agents STOP at honest boundaries — accept and
  convert to owner questions; every wall today became a same-day ruling.
