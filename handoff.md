# handoff.md — position of record (OVERWRITE every update, never append)

Updated: 2026-08-14 evening · branch: wip_v2 · tip: 24443a79 · NOTHING in
flight. Full gate GREEN at tip (test-rotate rot#2, excluded core 8, exit 0).
Read first: CLAUDE.md (THREE load-bearing additions today: scaffolding-is-
not-the-language §1 · linker-vocabulary tell §2 · one-name-one-meaning
leads §4) · ACTIVE plans · questions.md (the ruling record, #1–#48 ALL
RULED, none open).

## THE DAY — testing reached its destination; placement became the language
Landed, in order, every merge gate-verified:
- 3b commit 2: stateful actor providers DISPATCH (E0504/E0505/E0508).
- PLACEMENT #43: the roster is a RECORD — instances at computed offsets;
  the program is one nested plex. The realization ("the bootstrap's
  scaffolding is not the language") is CLAUDE.md §1 law.
- STACK Stage 0: six cells pin today's truth; THE FIND: an entry-tail
  raise EXITS 0 (crash = success; BROKEN-pinned, retired by Stage 3).
- #48 door E0762: rostered+dynamic mix refused (keyed on placement).
- #47: the Supervisor placed by the same law (root = plex field 0, read
  from Bootstrap.ck's own text); forwarder caller-context-free; the
  receiver-fact Rust channel DELETED; E0508's firing set measured EMPTY
  (kept as fail-closed proven-dead guard, retires S3 — owner may veto).
- F1: the second parameter parser DELETED (a third found in rewrite.rs
  and folded); R11 total-LOC ratchet lands EXACT-EQUALITY.
- STACK Stage 1: the frame is a PLEX; the two frames MEET — 193 declared
  frames measured SHORT (worst −80 B; ABI region + spilled temporaries
  unpriced); shipped honest as byte-pinned deltas + shrink-only ratchets
  (SHORTFALL_FNS=193 / WORST_SHORTFALL_BYTES=80 → 0 at own-the-frame,
  now schedulable with numbers). A green-by-coincidence proxy was
  measured and REJECTED.
- 3d — TESTING'S DESTINATION: the AssertActor (never Assert; one name
  one meaning) aggregates verdicts in state; TestBootstrap.ck IS the
  test-binary boot (a CkLang page, the owner's design); the sink is
  Verdict::observe over #47's three settled constants — soft_check is
  ONE line; the ambient cell DEAD: test_cell.rs/test_lower.rs/
  test_facts.rs deleted, CONDEMNED_COMPOUNDS = 0 (standalone zero gate),
  zero `= intrinsic` outside Floor.ck. #29 MOOT (the two partial loads
  WERE head()/entries(); deleted). Whole-tree −161 Rust / +225 CkLang.

## Rulings today (questions.md): #42–#48 + plan_call_stack's nine (#46,
seat model per owner re-cut: actor_size = header + state + Σ_R
concurrency(R) × (block_size(R) + stack_size(R)); instances ⊃ seats ⊃
frames, one Σ law) · #44 Assert::true → is_true (owner veto of widening).

## Doctrine (owner, live): "Reducing Rust's footprint is almost always the
best option." The audit found ≈−530..−620 recoverable from today's own
slices; F1 cut first. R11 (exact-equality total-LOC over ck_load +
desugar) now makes relocation-dodging impossible. R11's FIRST RAISE is
carried at 9243/5232 (3d's cross-crate accounting), justified in the rule
comment, PAID BACK by F3 — the raise comment dies when F3 lands.

## NEXT (owner order pending; recommended)
1. F3(b) — Program.ck expands to a real module; the boot text-splice and
   whole-closure re-parse die (−160..−250; pays R11's carried raise).
2. STACK Stage 2 — the trail (Ring at derived capacity; NO capacity until
   call_indirect priced from IndirectSig or refused on raising paths;
   KEY FRAME PINS BY NAME, not FnId — the repin note at 24443a79).
3. STACK Stage 3 — the report (fixes BOTH pinned observability defects:
   entry-tail swallowed crash · crashed-actor-despawns-Normal).
4. F2/F5/F6 quick cuts · effect-mock wiring (retires six carriers) ·
   own-the-frame (has its numbers) · seat term (Stage 4) · E0761+ doors.
THEN: grammar Stage 2 (ALONE) · sizes S1b/1c + 2–5 (S3 retires E0508,
E0762, ck_region mmap, the 392 condemned sites).

## Live §1 debts (tracked, loud)
Entry-tail swallowed crash (Stage 3) · crashed actor despawns Normal
(Stage 3, MANDATORY per #46(4)) · 193 frame shortfalls (own-the-frame) ·
`let x = Effect::op()` unresolved frame slot · a2 actor stacks NOT
COMPOSED (seat model, Stage 4) · dynamic spawns mmap (S3) · 392 condemned
alloc sites (S3) · 12 door carriers · composes-Error two BROKEN cells ·
while<64> magic capacity (F6) · R11 carried raise (F3 pays).

## Gates & invariants
- CELL_COUNT 374 · BROKEN 44 · UNMARKED 149 · architecture 37 rules ·
  frame pins 25 apps · R11 9243/5232 exact · SHORTFALL 193/80 shrink-only.
- TESTING POLICY: agents TARGETED bins only (TWO agents breached with one
  --workspace run each today — named in their merges; briefs re-tightened);
  ONE full test-rotate per merge batch.
- Machine: gate ONLY via test-rotate.sh · all else via rotate-exec.sh ·
  one build at a time (pgrep loop) · no synthetic load.
- Hard-won laws: verify base FIRST · manual worktrees only (and mind the
  cwd — a drifted cwd nests the worktree) · NEVER pipe a gate through
  tail (bit the orchestrator today: evidence destroyed, gate re-run) ·
  the orchestrator's own edits go through clippy too (a doc comment
  broke the gate) · rerere can auto-resolve counts to STALE values —
  re-check against tree truth at every merge · frame pins keyed on FnId
  churn with every stdlib page (key by name at Stage 2) · counts to tree
  truth · agents STOP at honest boundaries · seats for fresh regions,
  release-marks for live ones · linker/OS vocabulary in design = writing
  C · "ck_program" is the ObjectBuilder's symbol.
