# handoff.md — position of record (OVERWRITE every update, never append)

Updated: 2026-08-15 (stack-phase orchestrator) · wip_v2 tip at writing:
9a43edce — docs/ruling commits land there continuously (the watcher answers
questions.md under standing delegation); verify the tip yourself, trust the
tree not this line. TWO phases in flight, each on its own branch:
**STACK** (this session): `slice-stack-3` at 20df4f61, Stage 3 driven to its
close, blocked on ONE ruling (#55). **SOUNDNESS** (sibling session):
`slice-t0-soundness` at dc5c4003, queue REORDERED by #49 — placement leads.
Read first: CLAUDE.md (owner's MANDATORY RULE in its head, 2026-08-15) ·
laws.md · questions.md #49–#55 · plan_call_stack.md §3 Stage 3 ·
plan_stdlib.md (NEW, ratified #53) · gap_selfhost.md (STILL untracked).

## OPERATING RULES THE OWNER SET 2026-08-15 (binding on every agent)
- MANDATORY RULE (CLAUDE.md head, owner's own hand): no shortcuts, no
  workarounds; memory reserved at start, runtime NEVER allocs, provable;
  less Rust, more CkLang. An agent reaching for alloc or a new Rust shape
  is presumptively wrong.
- The CPU is damaged, a sibling agent shares it: EVERYTHING sustained via
  scripts/rotate-exec.sh / test-rotate.sh, cargo -p only, each verification
  run ONCE, single-digit container runs per slice, ONE full rotate per
  phase close, no --workspace, no synthetic load.
- questions.md is THE owner channel: file questions there, the watcher
  answers, rulings land as wip_v2 docs commits. ONE decision per question;
  every option must make the number SMALLER — a question offering debt
  maintenance is itself a defect (the #55 lesson, owner's rebuke).
- The architecture bin AND frame_reconcile are PER-SLICE gates, not
  close-only (this session burned two rotates learning it).

═══════════════════════════════════════════════════════════════════════════
## PHASE A — THE STACK (this session; slice-stack-3, worktree
## .worktrees/slice-stack-3, tip 20df4f61, UNMERGED)

### The one blocker — #55, filed, watcher pending
Rotate #2's only red: the frame-shortfall ratchet — 3b's reporter fns push
the measured shortfall 193→331 against 200; every row is the fold's KNOWN
blindness to machine costs (saves/outgoing/spills), ZERO regressions in
existing fns (verified against the pin diff). #55 offers only real
solutions (the first filing offered raising the ratchet; the owner rejected
it on sight; it was rewritten — no ratchet ever moves upward): (i) the fold
gains the target's call-ABI model — declared ≥ emitted provable pre-emit,
the gate flips to refusing under-cover; or (ii) own-the-frame now
(plan_call_stack §2.4's end state pulled forward) — declared IS the
measured layout, one truth. EITHER LANDS IN THIS PHASE; it does not close
red. On the ruling: dispatch the slice (Opus, in the worktree), verify
(architecture 37 + frame_reconcile + fmt/clippy 0/0 + touched bins, each
once), land, ONE green test-rotate, merge slice-stack-3 → wip_v2 (verify
base first — docs drift only expected; counts to tree truth), overwrite
this handoff.

### What stands on the branch (all other gates green)
- 5dc7edd3 **3a**: a crash is never exit 0 — the entry checks the cell
  AFTER its tail runs.
- f034404b **3b — THE REPORT**: the trail lands on the meta stream
  (ActorCrashed + N CrashFrame + ActorDespawned{Crashed}, framed by CkLang
  in Meta.ck); the DRIVER renders file:line:col + fn names from source it
  holds (ck_driver::crash_report — the reader half); span-only wire, no
  name enters the object; the Rust-authored report text KILLED. Cell
  renamed untrapped_raise_reports_its_call_stack, verdict unmoved.
- d5bf6a44 **3c — truth**: the actor path was ALREADY honest at 3b (same
  boundary emit, probed); machine-asserted: raise-site span, exactly one
  reason-2 despawn, ZERO frames until Stage 4. Compiler untouched.
- af617f0b **the pin**: Stage 3 LANDED in plan_call_stack.md except the
  reason word — Bootstrap.ck's unconditional Meta::despawned(1, 0) (§1.7).
  Kill RULED #50(a) (below), BLOCKED on the placement family; #46(4)'s
  same-slice mandate TRANSFERS to the first placement slice touching the
  raise cell.
- 18739e7d **gate fixes**: Meta.ck 18→16 condemned (shared
  Meta::crash_event framing — the file's own idiom, region never escapes,
  bytes proven unchanged, NOT a wrapper); M2 seam ratchet 3→1; fn_main.rs
  902→832 by extraction into compile/raise.rs; caps untouched. Named wins
  carried: crash_event can absorb despawned/arena_reclaimed/spawned_root
  (16→10) when a slice holds the actor_lifecycle budget; the scratch dies
  outright at placement.
- 20df4f61 **re-pin**: 25 apps gain exactly the 3b family rows (7 reporter
  fns, despawned's reroute, Time::now newly reached); nothing else moved.

### Gates at 20df4f61
architecture 37/37 · fmt clean · clippy -D warnings 0/0 (touched crates,
all targets) · crash_report 2/2 · meta 2/2 · raise_cell_size 3/3 · frame
pins blessed+committed · CONDEMNED_ALLOC_SITES_COUNT 392 unchanged ·
ARENA_SEAM_SITES_COUNT 3→1 · CELL_COUNT 376. Rotate history: #0 red
(architecture ×4 — fixed 18739e7d) · #1 red (frame pins — re-pinned
20df4f61) · #2 red (shortfall ratchet → #55).

═══════════════════════════════════════════════════════════════════════════
## PHASE B — TIER-0 SOUNDNESS (sibling session; slice-t0-soundness at
## dc5c4003, forks from 6b8f83e2 — its phase-close merge REBASES OVER the
## stack merges; verify base first, counts to tree truth, rerere lies)

Landed there: **S1 CLOSED** db53c129 (E0317 — undeclared type in ANY type
position; BROKEN 44→42) · **coherence made honest** dbf71bd2 (nominal
keying + triple-scoped impl-head completion; CELL_COUNT 374→376; the
accidental blanket impl that retyped Disc→i64 killed) · **S2 LANDED**
dc5c4003 by extraction (let-slot coercion relation, E0702; BROKEN 43→42;
slice-s2-parked deleted; slice-s2-commit2-parked 324f22d2 KEPT as the
placement-era reference — its alloc-free Sliceable views return when
placement lands, its Concat impl never does) · S7 is NOT a hole (E0719
refuses; pin cell = slice X) · probe facts: S3 element-type-blind E0715 ·
S4 alias opaque to sizes fold (spurious E0760) · S8 constant xs[9] past
bound checks CLEAN. The 3 ml_othello ratchet reds STAY RED, pinned to the
placement slice (#49) — honest migration state, never blessed. S8 ruling
(IndexOutOfRange, Ring owns circular) recorded for slice I; runtime half
DEFERRED behind the stack raise machinery (now landed — 3b unblocks it).

═══════════════════════════════════════════════════════════════════════════
## RULINGS 2026-08-15 (questions.md is the single store; these are pointers)
- **#49**: M1 REFUSED as malformed — the condemned table NEVER grows; S2 by
  extraction; ml_othello reds pinned to placement; TEMPORARIES PLACEMENT TO
  THE FRONT of the global queue.
- **#50 (a)**: the raise cell becomes a DECLARED CkLang record in ITS
  UNIT'S plex (per-unit, never global); reporter fns lose the handed-in
  cell: usize; raise_cell::SYMBOL deleted; Rust-negative; probes become
  cells; CRASH_ACTOR's dodge-pin freed; reproducible_emit the landing gate.
- **#51 (a)**: the stack phase closes at its honest position; the inline
  List-reservation law is SHARED machinery owned by neither phase; its
  first slice: RecordLayout of a declared List<T,N> field = descriptor +
  N×stride at a compile-time offset, position = the field's own offset, no
  ExprKind::Alloc.
- **#52** (watcher): the Alloc marker effect follows its operations.
- **#53**: plan_stdlib.md RATIFIED, three laws — semantics-clean promotion
  bar (interim-served List.ck stays; Alloc/Arena die in staging, never
  promote); two-root migration, duplicate is an ERROR, all three gates
  error-level IN P1; snapshot with STANDING cached-vs-fresh byte-identity;
  stdlib.o refused forever (that sentence is SOLL).
- **#54 PENDING**: the snapshot as first-class provable library artifact
  (owner's C#-assembly direction: checked HIR + proven facts,
  AOT-composed, no runtime loading/JIT/reflection).
- **#55 PENDING**: the shortfall real-solution choice (Phase A blocker).

═══════════════════════════════════════════════════════════════════════════
## NEXT (global order — everything converges on placement)
1. #55 ruled → shortfall slice lands on slice-stack-3 → ONE green rotate →
   merge into wip_v2 → overwrite this handoff.
2. **THE PLACEMENT FAMILY** (the one global front-of-queue; #49, #50,
   #51 r3, and plan_stdlib's task list all converge on it):
   first slice = the inline List-reservation law (#51 r3's exact spec);
   second = the freestanding-main plex row (a unit is a unit, one law);
   then the raise-cell record (#50 — kills Bootstrap's reason-word lie in
   the same slice, deletes the SYMBOL, frees CRASH_ACTOR) · temporaries
   placement (#49's slice — Arena::alloc loses its callers, Arena.ck
   deletes whole, 392 condemned sites retire, ml_othello reds flip with
   alloc-free Disc impls, reference 324f22d2) · Meta.ck's scratch dies.
   High blast radius: stage it, byte pins in place, owner visibility at
   each cut.
3. **plan_stdlib P0/P1**: the inventory, then src/cklang/stdlib with its
   three error-level gates in the SAME slice; P2 (snapshot) after P1,
   shaped by #54's ruling.
4. The soundness queue resumes per #49's order: Z (S3+S4) · X (S7 pin) ·
   I (S8a, record the ruling as its questions.md number) · E (S6 effect
   rows + the 268-pair row debt, re-measure first) · then its own
   phase-close rotate + merge.
