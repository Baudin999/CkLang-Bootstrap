# handoff.md — position of record (OVERWRITE every update, never append)

Updated: 2026-08-14 · branch: wip_v2 · tip: see log (placement merged at
ba1529e9 + questions/docs commits after) · full test-rotate gate RUNNING for
the batch (Stage 0 + placement). Read first: CLAUDE.md (two NEW load-bearing
additions today: "the bootstrap's scaffolding is not the language" §1;
"one name, one meaning, project-wide" leads §4) · ACTIVE plans ·
questions.md (COMPRESSED to the ruling record; #1–#46 RULED, #47–#48 OPEN).

## TODAY'S LANDINGS
- 3b COMPLETE (call surface, 3522a603): stateful actor providers dispatch;
  E0504/E0505/E0508 refusals per #42; forwarders via ReleaseSeat+hop.
- #45 carrier re-attribution (d1faa73e).
- PLACEMENT (#43, 6c89d808/ba1529e9): the roster is a RECORD — instances at
  computed offsets (running Σ of the numbers sizes already reports, keyed by
  roster-position id); ck_program_plex via the generic CellBase path; boot
  splits ck_start_at/ck_start at the scaffolding line; placed stop =
  deregister (no munmap, #17∘#43); E0761 landed (unreachable today).
- STACK Stage 0 (56b644da/3b6d5be6): six cells pin today's truth. THE FIND:
  a loop-bound raise in the ENTRY TAIL exits 0 — a crash indistinguishable
  from success (BROKEN-pinned beside its control). E0760 already refuses
  unbounded recursion at check (plan Stage 5 half-done). composes-Error
  delivers neither stacktrace nor hint (2 BROKEN pins).

## RULINGS TODAY (questions.md, all committed)
#43 placement (the realization → CLAUDE.md §1) · #44 Assert::true RENAMED
is_true, widening withdrawn (one-name-one-meaning → CLAUDE.md §4) · #45
carriers · #46 plan_call_stack all nine — (1) RE-CUT BY OWNER to the SEAT
model: actor_size = header + state + Σ_R concurrency(R) × (block_size(R) +
stack_size(R)); program = instances ⊃ seats ⊃ frames, one Σ law, three
levels; (2) trail in the propagation branch (NO capacity until
call_indirect priced from IndirectSig or refused on raising paths);
(3) span-only types; (4) report is CkLang + Bootstrap reason-0 defect fix
MANDATORY; (6) reconcile-gate reports per-fn delta; (7) proofs E0761+.

## NEXT (owner order; 3d path fully ruled)
1. Close the batch: full test-rotate gate result → handoff update.
2. #47/#48 rulings (E0508 re-cut via placed Supervisor · rostered+dynamic
   interim door) — OPEN, watcher/owner.
3. Test-binary boot slice (testfloor gains the boot phase — #43 prereq).
4. WithMutTarget/MixedArmValues codegen slice (Assert handlers are
   `state with mut` bodies; also retires ml_othello's carrier).
5. 3d proper: Assert actor (check/is_true/equal per #44 — ZERO parser
   edits), sends to the PLACED instance, Test::run kills after reporting
   (#39); the four condemned Test forms retire (CONDEMNED_COMPOUNDS 4 → 0);
   #29 re-check.
6. STACK Stages 1–6 per #46 (Stage 5 half-done already) — can interleave.
THEN: grammar Stage 2 (ALONE) · sizes S1b/1c + 2–5.

## Live §1 debts (tracked, loud)
Entry-tail swallowed crash (BROKEN cell, retired by STACK Stage 2/3) ·
rostered+dynamic stop-leak interim (#48 pending) · supervisor registry
capacity raise · E0901 cross-module cycles (STACK) · a2 actor stacks NOT
COMPOSED (→ plan_call_stack; placement is the level-1 prerequisite) · 392
condemned alloc sites (S3) · 12 door carriers (6 re-attributed to
effect-mock wiring) · composes-Error undelivered fields (2 BROKEN cells).

## Gates & invariants
- CELL_COUNT 370 · BROKEN 44 (authored defect pins, named) · UNMARKED 149.
- TESTING POLICY: agents TARGETED bins only; ONE full test-rotate per merge
  batch; container sweeps only when pins move.
- Machine: gate ONLY via test-rotate.sh · all else via rotate-exec.sh ·
  one build at a time (pgrep loop) · no synthetic load.
- Hard-won laws: verify base FIRST · manual worktrees only · never pipe a
  gate through tail · counts to tree truth · agents STOP at honest
  boundaries · a record literal seated over a LIVE region re-runs field
  initializers (state wipe) — seats for fresh regions, release-marks for
  live ones · linker/OS vocabulary in a design decision = you are writing
  C (the record law over the program plex is the answer) · "ck_program" is
  the ObjectBuilder's own symbol — taken.
