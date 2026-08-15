# handoff.md — position of record (OVERWRITE every update, never append)

Updated: 2026-08-15 · wip_v2 tip: 6bf42c29 — the STACK agent merged
its Stage 2 (THE TRAIL) under this session; slice-t0-soundness (now at
dc5c4003) still forks from 6b8f83e2, so the phase-close merge REBASES OVER
Stage 2 (verify base first, counts to tree truth). This session: the TIER 0
SOUNDNESS orchestration (gap_selfhost.md §2), on branch `slice-t0-soundness`
(worktree .worktrees/slice-t0-soundness), UNMERGED — one full test-rotate +
merge happen when the phase closes, not before. The STACK agent runs in
parallel (its own session, .worktrees/slice-stack-2); S5 is THEIRS
(retires at their Stage 3) and was excluded here. Their position
is theirs to record. Read first: CLAUDE.md (the owner wrote the MANDATORY
RULE into its head 2026-08-15) · laws.md · questions.md ·
gap_selfhost.md (STILL UNTRACKED — owner has not committed or re-ruled #6).

## M1 IS RULED — #49, and it reorders the queue
**REFUSED AS MALFORMED (owner, 2026-08-15, via the watcher): none of
(a)/(b)/(c) — all three were workarounds.** The real answer: `set_cell`
writes one 8-byte slot at a compiler-known offset in a fully-determined
512-byte board; it reaches `os_acquire` only because the bootstrap lowers
every producing expression by acquiring a region at runtime. The defect is
that the compiler does not yet compute the RESULT SLOT of temporaries —
the retirement plan_determinism.md:82-84 already names. Consequences,
all executed: the table never grows; 324f22d2 NOT cherry-picked (branch
kept as parked reference — its measurements and alloc-free Sliceable views
return when placement lands, its Concat impl never does); S2 landed by
extraction (dc5c4003); the 3 ml_othello ratchet reds STAY RED, pinned to
the placement slice — honest migration state, never blessed;
**TEMPORARIES PLACEMENT is now the front of the queue.** Standing law in
CLAUDE.md's head, owner's own hand: no shortcuts, no workarounds; memory
reserved at start, runtime never allocs, provable; less Rust, more CkLang.
Machine directive (same day): be gentle — broken core, sibling agent;
EVERYTHING sustained goes through scripts/rotate-exec.sh, cycle the cores.

## THE SESSION — five of eight holes moved; two landed, one at the wall
Tier 0 = the bootstrap's under-checking holes (gap_selfhost.md §2, S1–S8).
Landed on slice-t0-soundness, each verified by the orchestrator's own hand:
- **S1 CLOSED — db53c129.** Type positions are name-resolved: undeclared
  type in ANY type position is **E0317** (minted, docs/errors/E0317.md; next
  free in the E03xx band). One generic walk over `SyntaxKind::TypeExpr`, no
  per-position arms, no name probes; the one flagged line ("Tuple" in the
  PRE-EXISTING residual table beside Unit/Nothing, value-inert, three-forms
  law cited) was reviewed and accepted. Both cells flipped to E0317;
  BROKEN 44→42, MAX_UNTRAPPED_DIAGNOSTICS 87→84. First catches: corpus
  trapped `IntegerOverflow` BY NAME with no declaration anywhere (now
  declared in Types.ck per the locked primitives doc) · `Duration` →
  `TimeSpan` (temporal roster). Net Rust +541 — mechanism (the walk), all
  content landed as .ck.
- **THE SIXTH FINDING (unnumbered in the paper) — the accidental blanket
  impl.** S2's new check caught ml_othello laundering `List<Disc>` through
  `impl Concat<List<Int,…>>`: coherence keying wildcarded EVERY type
  argument, not just the impl's own generics — `++` silently retyped Disc
  elements to their i64 repr. The fn boundary always refused this; the
  unchecked let slot hid it.
- **Coherence made honest — dbf71bd2 (owner approved "land the chain").**
  OPTION B, chosen because it revises NO lock: (a) nominal keying — a
  concrete Nominal argument discriminates; only Ty::Var/sizes wildcard
  (docs/coherence.md implemented verbatim); (b) impl-head completion — a
  bare head inside an impl naming the impl's OWN constructor denotes the
  head's full type, triple-scoped (impl scope only · own constructor only ·
  declines when the head names two+ distinct types with that constructor) —
  which implements List.ck:76-84's "bound-free is load-bearing" instead of
  rewriting it. The stdlib's 9 bare signatures untouched; `conforms`
  untouched (unreachable under B). Cells +2 (CELL_COUNT 374→376):
  `list_concat_on_a_user_element_type_has_no_impl` WORKS E0728 · Rust
  `newtype_ctor_outside_an_impl_is_under_determined` BROKEN E0722 pin (the
  E0706-family hole — pinned, deliberately not fixed). Net Rust +222.
  REJECTED on the way: prefix-wildcarding `assignable` (would make bounds
  stop being an obligation at every boundary — invariance stands).
- **S2 LANDED — dc5c4003 (extracted from slice-s2-parked; that branch is
  now deleted).** The let slot runs the coercion relation (plan_values_02
  §1b's first surface): `let b: Bool = 5` → **E0702** (reused — the
  registry treats it position-independently; e0702_slot builder per the
  e0719 precedent), via `coercion_exists` whose FIRST case is `assignable`
  itself + the two written coercion clauses (scalar same-class, container
  bound-only, empty formers, tuple bridge). Widening String<16>→String<64>
  preserved; E0317 interplay correct (one hole, one diagnostic);
  `let n: u8 = 300` stays clean BY LAW (§1.5 ireduce is total — "they
  asked for the low byte"). BROKEN 43→42 tightened in the landing commit;
  the parked commit's superseded coherence draft was discarded (dbf71bd2
  stands). Capability gate 2/2 green at dc5c4003.
- **S7 is NOT a hole** — probed at tip: a missing match arm IS refused,
  E0719. The paper's gap collapses to authoring the pin cell (slice X).
- **Probe facts at tip (re-established; findings.md is gone):** S3 —
  `List<u8,2> = [8 elems]` checks CLEAN, Int control fires E0715 (element-
  type-blind over-measure) · S4 — `type Toks = List<Int,8>` draws spurious
  E0760, bare type clean (alias opaque to the sizes fold) · S8 — worse than
  the paper: CONSTANT `xs[9]` past the BOUND of `List<Int,8>` checks clean.

## Rulings this session (owner, verbal — record in questions.md with slice I)
- **S8: an out-of-range list index raises `IndexOutOfRange` — never wraps,
  never reads the zero slot. `Ring<T, size>` owns circular semantics.**
  Check-time half (constant index vs bound — provable, so a compile
  ERROR per §1) is slice I. Runtime half (dynamic index / past-written-
  length raise) DEFERRED behind the stack agent's raise-machinery rework.
- **"Land the chain"** — approved; executed as option B (no lock revised).
- Standing directives: shrink Rust, never grow arms (L3 enforced per slice,
  deltas reported honestly — the soundness slices add MECHANISM: +541 the
  resolution walk, +222 coherence honesty, +209 parked S2) · worktrees ·
  be LIGHT on the machine (one shared worktree, sequential agents, cargo
  check iteration, targeted test bins only, ONE test-rotate per phase).

## NEXT (in order — REORDERED by #49; placement leads)
1. **TEMPORARIES PLACEMENT (the #49 slice)** — the compiler computes the
   result slot `(offset, size)` of every producing expression; the
   annotated `let` bound (S2's law, just landed) is the narrowing fact the
   fold reads. Design FIRST from docs + plan_sizes §3 / plan_determinism
   retirement — no new surface expected (`++` and the let annotation are
   the surface; the gap is the LOWERING). Endpoint: `Arena::alloc` has no
   caller, `Arena.ck` deletes whole, all 392 condemned sites retire, the
   3 ml_othello reds flip green with the Disc impls returning ALLOC-FREE
   (reference: slice-s2-commit2-parked, 324f22d2 — kept for that day).
   High blast radius: stage it, Stage-0 byte pin in place, owner visibility
   at each cut.
2. **Slice Z** (S3+S4): E0715 for every element type (likely DELETING an
   Int-narrowness, not adding arms) + aliases transparent to the sizes
   fold; probes become cells.
3. **Slice X** (S7): the E0719 pin cell. Trivial.
4. **Slice I** (S8a): constant index ≥ bound refused at check; the ruling
   recorded in questions.md as its next number.
5. **Slice E** (S6): effect rows both directions — E0413 under-declared +
   the reserved E05xx over-declared, direct-incurrence law
   (docs/effect-rows.md, LOCKED 2026-05-27). KNOWN SIZE: landing E0413
   collects the measured 268-pair row debt in the SAME slice (224 Assert /
   39 Panic / 3 Log / 2 TaskStore, re-measure first — numbers are
   2026-08-13) + the greeter planted over-declare flips its expectation
   (the defect itself stays, docs/effect-rows.md:65-67).
6. ONE full `scripts/test-rotate.sh` on the branch → merge slice-t0-
   soundness into wip_v2 (verify base FIRST — the stack agent lands there
   too; counts to tree truth at the merge, rerere lies).

## Gates & machinery (this branch)
- CELL_COUNT 376 · BROKEN 42 (S2 landed, ratchet tightened) · new codes:
  E0317 live, E0702 gained the slot surface · parked branch:
  slice-s2-commit2-parked (324f22d2) — KEPT as the placement-era reference
  (#49); slice-s2-parked deleted after extraction.
- Every slice so far: fmt 0 · clippy -D warnings 0/0 · targeted suites 0
  failed (except the 3 ml_othello ratchet tests, red PINNED TO the
  placement slice per #49 — honest red, never blessed). No --workspace run
  was made by anyone (L12 held).
- Machine: rotate-exec.sh for everything, pgrep one-build guard, the gate
  only via test-rotate.sh, broken core 8 excluded, no synthetic load;
  owner reminder 2026-08-15: sibling agent active, cycle cores, be gentle.
