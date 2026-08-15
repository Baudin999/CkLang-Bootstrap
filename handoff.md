# handoff.md — position of record (OVERWRITE every update, never append)

Updated: 2026-08-15, session close (stack-phase orchestrator) · wip_v2 tip
moves continuously (watcher + sweep agents land docs there) — verify the
tip yourself, trust the tree not this line. TWO phases in flight:
**STACK** `slice-stack-3` at 20df4f61 (worktree .worktrees/slice-stack-3,
clean — the #55 equality attempt STOP-REPORTED, nothing half-landed),
blocked on ONE ruling (#56). **SOUNDNESS** `slice-t0-soundness` at
dc5c4003, queue reordered by #49. Read first: CLAUDE.md — §0 head
(MANDATORY RULE) AND the NEW §3a Process (DONE never a green boundary;
DEBT IS NEVER OK — an implementable fix is an unpaid bill, paying it
outranks new work; the only lawful states are FIXED or blocked on ONE
named owner decision actively pursued) · laws.md · questions.md #49–#56 ·
plan_call_stack.md §3 · plan_stdlib.md (RATIFIED #53, amended #54) ·
gap_selfhost.md (STILL untracked).

## OPERATING RULES (owner, 2026-08-15 — binding on every agent)
- MANDATORY RULE (CLAUDE.md head): no shortcuts, no workarounds; memory
  reserved at start, runtime NEVER allocs, provable; less Rust more
  CkLang. Anything alloc-shaped or new-Rust-shaped is presumptively wrong.
- §3a Process: strive for DONE; debt never OK; small agent tasks; work in
  worktrees, merge to wip_v2; never meander — every action traces to §0
  and an active plan.
- Damaged CPU, sibling agents: rotate-exec/test-rotate wrappers, cargo -p
  only, each verification ONCE, single-digit container runs per slice,
  ONE full rotate per phase close. architecture + frame_reconcile are
  PER-SLICE gates.
- questions.md is the owner channel (watcher answers; monitor "-> #NN").
  ONE decision per question; every option must SHRINK the number.

═══════════════════════════════════════════════════════════════════════════
## PHASE A — THE STACK (slice-stack-3 at 20df4f61, UNMERGED, worktree clean)

### Standing (all gates green except the #55 equality work, not yet begun)
5dc7edd3 3a (crash never exit 0) · f034404b 3b (THE REPORT: trail on the
meta stream, CkLang-framed, driver-rendered, Rust report text killed) ·
d5bf6a44 3c (actor path machine-asserted honest: raise span, one reason-2
despawn, zero frames till Stage 4) · af617f0b (Stage 3 pinned in
plan_call_stack.md; reason-word kill ruled #50a, gated on placement,
#46(4) transfers) · 18739e7d (arch gate fixes: Meta.ck 18→16 via shared
crash_event; M2 seam 3→1; fn_main split, caps untouched) · 20df4f61
(honest re-pin: 25 apps, exactly the 3b family rows).
Gates at tip: architecture 37/37 · fmt/clippy 0/0 · crash_report 2/2 ·
meta 2/2 · raise_cell_size 3/3 · CONDEMNED 392 · CELL_COUNT 376.
Rotate history: #0 red (arch ×4, fixed) · #1 red (pins, re-pinned) ·
#2 red (shortfall — the open item).

### The #55/#56 position — MEASURED, the ruling's own stop-trigger honored
#55 RULED (i-exact): declared == emitted, both directions, error-level,
per emission; inventory + ratchet + frame_pin table DELETED on landing; no
slack, nothing pinned. The implementing agent probed ALL 993 emitted fns
(one container-free run) and STOPPED with proof: machine frame =
callee-saves + explicit slots + spills + outgoing (law verified
zero-residual, cranelift 0.133.1); outgoing + explicit slots are exact
functions of source; SAVES AND SPILLS ARE REGALLOC2'S FREE CHOICES (two
source-identical Meta.ck fns differ by 16 B spill) — a fold reproducing
them is fitted to the allocator = measurement wearing the fold's name =
(ii), refused. True work-list under exact equality: 839/993 (331 short +
508 OVER). 93 fns already have calls + zero frame — the target shape.
**#56 FILED, PENDING (the ONE decision):** EMISSION OBEYS THE FOLD —
call-crossing values placed in frame-plex slots by the Σ law → saves and
spills vanish structurally, emitted = align16(plex) + outgoing, equality
structural. This IS #49's temporaries placement arriving at the frame,
and the MANDATORY RULE's own sentence made machine truth. Price stated in
the question: every emitted byte moves, wholesale re-pins, codegen blast
radius, staged slice. Prerequisite probe named: clobber_size == 0 readback
on one forced fn. Worktree byte-identical to 20df4f61 — nothing to clean.

### DUE IN THIS PHASE, not carryable (§3a — the peer session's enforcement,
### verified against questions.md #46(2))
The trail-guard DEBT: the guard is proven dead only over the APP's
modules — a stdlib raise chain can truncate the REPORT. An implementable
fix exists NOW (refuse unpriced raising chains at check — the door
pattern; or widen the trail fold over the closure). §3a makes carrying it
unlawful. It lands BEFORE the phase-close merge; the DEBT flag in #46(2)
is deleted by the fix, never renarrated.

═══════════════════════════════════════════════════════════════════════════
## PHASE B — TIER-0 SOUNDNESS (slice-t0-soundness at dc5c4003; forks from
## 6b8f83e2 — its close REBASES over the stack merges; verify base first)
S1 CLOSED db53c129 (E0317) · coherence honest dbf71bd2 · S2 LANDED
dc5c4003 by extraction (E0702 let-slot; BROKEN 42) · S7 not a hole (E0719;
pin cell = slice X) · S3/S4/S8 probe facts stand · 3 ml_othello reds
PINNED to placement (#49) · S8 ruling (IndexOutOfRange; Ring owns
circular) recorded for slice I; its runtime half unblocked by 3b's raise
machinery. 324f22d2 kept as the placement-era reference.

═══════════════════════════════════════════════════════════════════════════
## RULINGS (questions.md is the single store; pointers only)
#49 M1 refused; condemned table never grows; placement to the front.
#50(a) raise cell = declared record in ITS UNIT'S plex; Rust-negative;
  SYMBOL dies; reason-word kill same-slice; reproducible_emit gates.
#51(a) stack phase closes honest; inline List-reservation law is shared
  machinery, first slice of the placement family (exact spec in ruling).
#52 Alloc marker effect follows its operations. #53 plan_stdlib ratified
  (three laws). #54 the provable library artifact — C#-assembly SHAPE,
  never its runtime; NO JIT EVER, the compiler is everything; input to
  compilation, never execution. #55 (i-exact) equality — see Phase A.
**#56 PENDING — the one decision blocking everything in Phase A.**

═══════════════════════════════════════════════════════════════════════════
## NEXT (owner's order, 2026-08-15: finish the stack, then move the stdlib)
0. **FIRST SLICE, before anything else — the WRITE-IT-IN-CKLANG gate**
   (owner rebuke, 2026-08-15, session close): an error-level arch rule —
   any NEW .rs file, and any slice whose net Rust delta is positive,
   FAILS unless a justified allow-list row names why it cannot be CkLang
   (the floor test: mechanism the language cannot yet express, nothing
   else qualifies). The rule exists because briefs alone did not hold.
   AND: `ck_driver/src/crash_report.rs` + its Rust test assertions are a
   KILL target, not an asset — the reader is the Meta.ck framing law run
   backward; re-express reader + stream verification as a CkLang verifier
   unit/actor (spans→file:line:col is newline counting over Bytes; the
   fn name is a source slice). Rust keeps only "run it, forward the exit
   code."
1. #56 ruled → the equality slice family: probe (clobber readback) →
   frame-plex placement lowering → structural equality gate → inventory +
   ratchet + frame_pin table DELETED → wholesale honest re-pins
   (reproducible_emit, sizes_pin — the numbers were wrong before; say so).
2. The #46(2) trail-guard bill — BEFORE the phase-close merge.
3. ONE green test-rotate → merge slice-stack-3 → wip_v2 → handoff.
4. Finish the stack (§3a DONE bar): placement prerequisites (#51 r3 inline
   List-reservation law · freestanding-main plex row) → the raise-cell
   record #50a (kills Bootstrap's reason-word lie same-slice, folds
   despawned/arena_reclaimed/spawned_root into crash_event 16→10, frees
   CRASH_ACTOR) → Stage 4 (arena stack term; file the ONE ruling first:
   max_R vs Σ·concurrency, cite docs/actors.md run-to-completion) →
   Stage 5 (unbounded chain refuses at check; 2b depth fold + door
   pattern). Stage 6 alone stays gated — on plan_grammar P5, recorded as
   exactly that. THE STACK IS FINISHED only when all of the above is
   landed.
5. plan_stdlib P0 (criterion over every module → first wave + staging pin
   list) and P1 (one cutover slice: src/cklang/stdlib, git mv, two-root
   load duplicate-as-ERROR, three gates error-level IN the slice, scripts
   + probe recipe + stdlib_faults flipped). FULLY SOLL: each promoted
   module verified against docs/ and the canonical .ck design files —
   contradictions filed, never papered. P2 (#54 artifact) designed after
   P1, sign-off before implementation.
6. The soundness queue per #49: Z · X · I · E → its own rotate + merge.
