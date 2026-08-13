# handoff.md — position of record (OVERWRITE every update, never append)

Updated: 2026-08-13 · branch: wip_v2 · tip: 1bb0abb7 · ONE slice in flight.
Read first: CLAUDE.md · ACTIVE plans · questions.md (#1–34 RULED; #35 OPEN —
the determinism blocker) · cpu_broken.md. Owner directive: close the
DETERMINISM and TESTING milestones; grammar Stage 2 + sizes 2–5 TOMORROW.

## Position
- plan_determinism: U0 + U1-pre LANDED (652efbc7): fold reads String<N>;
  inventory 396 → 50 components / 12 apps (bare String IS String<64> by
  the locked alias — no String residue). U1 STOPPED HONEST on #35: the
  door's composed footprint under-reports — actor call-stack region is
  hardcoded 0 (mem.rs empty frames slice) and cross-module call edges are
  DROPPED (recursion.rs same_module_callees) — a door today certifies
  blind spots as proven. #35 fork awaits owner: (a) U1-pre2 truthful
  composition first (REC), or (b) rescope door to analysis rows. E0760
  plumbing confirmed ready. U2 (arch rule) after U1.
- TESTING: 1..3a, 3c-i, DI-at-check, 3c-ii, tick-drain, effect graph
  (ck_effects, 02853188), LC8 (29cdfc36: call_indirect carries declared
  IndirectSig, one emit site, zero observables moved), Program.ck
  (cc7db4ed: roster const instances: List<Tuple<TypeRef, Int>>, boot as
  load-time desugar in Bootstrap.ck, opt-in proven 37 pins unmoved,
  E0606/E0607) ALL MERGED. IN FLIGHT: boot-entry unification (#34's
  remainder: fn-main apps boot the roster; BROKEN cell
  program_boot_does_not_reach_a_fn_main_entry flips). THEN: 3b-general
  (#33 items 3+4: config->instance DI + E0504/E0505 + threading via
  carries_only) → 3d (Assert actor, roster check/true/equal, `true` via
  name_slot.rs one-liner, CONDEMNED_COMPOUNDS 4 → 0). #29 re-check at 3d.
- plan_sizes: S0+S1a LANDED. S1b/1c queued (TOMORROW with 2–5).
- plan_grammar: M20=64/list_lit=128 + M23 site follow (1bb0abb7). Stage 2
  TOMORROW, ALONE.
- plan_call_stack: nine [PROPOSED] — #35(a) composition work is adjacent;
  owner flagged, not blocking the interim summation if (a) is ruled.
- Known live §1 items: Supervisor registry capacity = runtime raise
  (derive from Supervisor.ck's 64 declared rows — own slice, in
  docs/actors.md Open) · #35's two composition gaps.

## In flight
- .worktrees/slice-boot-entry (base cc7db4ed, agent live): entry shell
  calls fn main; opt-in law is the guard (pins must not move); may delete
  Bootstrap's Main::Main spawn if in reach.
Counts at merge → tree truth (now 357 cells / 43 BROKEN / 149 UNMARKED).

## Next
1. #35 ruling → U1-pre2 (cross-module edges + composed call-stack) → U1
   door (E0760, check, shrink-only carrier ratchet) → U2. Closes
   DETERMINISM.
2. boot-entry merge → 3b-general → 3d. Closes TESTING.
3. TOMORROW: grammar Stage 2 (ALONE) · sizes S1b/1c then 2–5 · E0413 ·
   .ckh-headers (#19) · Coerce design pass · effect AST/Runtime.

## Open owner decisions
- #35 (determinism door fork — REC (a)) · plan_call_stack nine [PROPOSED]
  · effect-rows two [PROPOSED] · machine items (offline-core16 install,
  BIOS, RMA; C10: containerd+docker+claude pinned E-cores, kcryptd
  workqueue mask offered).

## Gates & invariants
- Full BATCH gate GREEN at 1bb0abb7 (rot#21, excluded core 46, exit 0).
- TESTING POLICY (owner, core-wear): agents run TARGETED bins only, never
  --workspace; orchestrator runs ONE full test-rotate gate per merge
  batch; container sweeps only when pins move.
- CELL_COUNT 357 · BROKEN 43 · UNMARKED 149 — tree truth at every merge.
- Hard-won laws: verify base FIRST · manual worktrees only · one build at
  a time (pgrep loop) · rotate-exec.sh everywhere (--serial for serial) ·
  never pipe a gate through tail · a stdlib comment edit can move the
  grammar M-table (site+value reconciled — expect it) · agents STOP at
  honest boundaries — accept as results.
