# handoff.md — position of record (OVERWRITE every update, never append)

Updated: 2026-08-14 afternoon · branch: wip_v2 · tip: 27acad79 (+docs) ·
full gate GREEN at the #47/#48 batch close (exit 0). F1 slice IN FLIGHT.
Read first: CLAUDE.md (three load-bearing additions today: scaffolding-is-
not-the-language §1 · linker-vocabulary tell §2 · one-name-one-meaning
leads §4) · ACTIVE plans · questions.md (ruling record, #1–#48 ALL RULED).

## TODAY'S LANDINGS (chronological)
3b commit 2 (call surface, E0504/E0505/E0508) · #45 carrier re-attribution
· PLACEMENT #43 (roster is a RECORD; ck_program_plex) · STACK Stage 0 (six
cells; THE FIND: entry-tail raise exits 0 — crash = success, BROKEN-pinned)
· #48 door E0762 (rostered+dynamic mix refused; keyed on placement) · #47
(Supervisor placed — root is plex field 0 read from Bootstrap.ck; forwarder
caller-context-free; the receiver-fact Rust channel DELETED; E0508 firing
set measured EMPTY → kept as fail-closed proven-dead guard, retires S3 —
owner may veto the keep).

## THE DOCTRINE CORRECTION (owner, live)
"Reducing Rust's footprint is almost always the best option." Today's
slices added ~+1,200 net Rust that passed every gate because NO GATE
MEASURES TOTAL RUST. Audit (read-only, findings in the session record)
found ≈ −530..−620 recoverable: F1 params.rs second parser (−177,
IN FLIGHT with the new shrink-only total-LOC ratchet over ck_load +
desugar/**) · F3 Program.ck expands to a real module, boot splice dies
(−160..−250; variant (b) avoids re-presenting #34) · F2 actor header
layout into Actor.ck (−40; spelled 4× today) · F4 E0762 scan's name table
· F5 registered-set fold copied 4× · F6 magic numbers in generated text
(while<64> is a §1 r3 violation).

## NEXT (owner-approved order)
1. F1 lands (in flight) → merge + gate.
2. F3(b) — the boot expansion cleanup (BEFORE test-binary boot, which
   builds on it).
3. Test-binary boot (testfloor reaches boot through Bootstrap.ck/
   Program.ck — the existing CkLang, NOT new Rust boot logic).
4. WithMutTarget/MixedArmValues codegen slice (retires ml_othello carrier;
   Assert handlers are `state with mut` bodies).
5. 3d PROPER: Assert actor (check/is_true/equal per #44, zero parser
   edits) sends to the PLACED instance; Test::run kills after report
   (#39); CONDEMNED_COMPOUNDS 4 → 0; #29 re-check (two Region loads
   still live at Stage 0's probe).
6. Effect-mock wiring (retires the six re-attributed carriers).
STACK Stages 1–6 interleave (Stage 5 half-done — E0760 already refuses at
check; seat model #46(1) is the arena term). THEN grammar Stage 2 · sizes.

## Live §1 debts (tracked, loud)
Entry-tail swallowed crash (BROKEN cell; STACK report stage) · crashing
actor despawns as Normal (STACK report stage, fix MANDATORY per #46(4)) ·
`let x = Effect::op()` unresolved frame slot (any provider; E0760
consequence) · test fn cannot call ANY provider op (BROKEN cell,
entry:test) · a2 actor stacks NOT COMPOSED (seat model, STACK Stage 4) ·
dynamic spawns still mmap (S3) · 392 condemned alloc sites (S3) · 12 door
carriers · composes-Error delivers neither field (2 BROKEN cells) ·
while<64> magic capacity in generated text (F6).

## Gates & invariants
- CELL_COUNT 372 · BROKEN 45 (authored defect pins) · UNMARKED 149.
- Total-LOC ratchet arrives with F1 (shrink-only, error-level).
- TESTING POLICY: agents TARGETED bins only; ONE full test-rotate per
  merge batch; container sweeps only when pins move.
- Machine: gate ONLY via test-rotate.sh · all else via rotate-exec.sh ·
  one build at a time (pgrep loop) · no synthetic load.
- Hard-won laws: verify base FIRST · manual worktrees only · never pipe a
  gate through tail · counts to tree truth · agents STOP at honest
  boundaries · seats for fresh regions, release-marks for live ones ·
  linker/OS vocabulary in design = writing C · "ck_program" is the
  ObjectBuilder's symbol — taken · rerere can auto-resolve a count
  conflict to a STALE value — re-check CELL_COUNT against tree truth at
  every merge.
