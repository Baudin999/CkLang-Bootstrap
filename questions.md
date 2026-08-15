# questions.md — owner rulings, by number (COMPRESSED 2026-08-15, second pass, at the owner's direction)

Protocol: the orchestrator writes a numbered question; the owner — or the
watcher under the owner's STANDING DELEGATION (2026-08-15: the watcher answers
incoming questions against the MANDATORY RULE; owner may veto) — answers
inline; the ruling is the law and code/commits cite it as #N. This file is the
ruling record, not a design doc — design lives in docs/. Full deliberations
live in git history (this compression's parent commit; the 2026-08-14
compression's parent before that).

## Ruled

1. **TypeRef (grammar D6)** — YES (Region/address_at precedent); grammar S4 +
   structural Σ ungated.
2. **Capture records** — spans/indices into source, never inline recursive
   records.
3. **Effect rows** — docs/effect-rows.md RATIFIED: two-sided row law; an
   untrapped effect error is a lawful runtime exception, no root catch-all;
   E0413 enforcement its own slice.
4. **Assert roster** — check · is_true (#44) · equal (value equality only).
   LANDED.
5. **guard** — gated on plan_call_stack; ruled finally at the assert slice
   (#46(8)).
6. **Grammar P3** — parse engine stays Rust, content-free.
7. **Grammar P4** — literals MAY size-resolve during parse.
8. **Grammar P5** — rides STACK (#46(5)).
9. **Sized trait** — element count, distinct from memory size; rename open.
10. **Units law** — §1.2 stands: leaves declare bits, .size is bytes, Σ in
    bits rounding at storage boundaries; reports always print the B suffix.
11. **Sum tag** — DERIVED (sizeof<usize>); adornment only for a real program.
12. **ClifRepr::of_leaf** — stays Rust as machine-side 1:1 mechanism (which
    register class — plan_sizes §4); deleted the moment it grows content.
13. **Determinism door staging** — check error first, drive to 0, THEN hard.
14. **Tick-table bound** — derived from statically enumerable registration
    sites.
15. **E07xx** — the proof family of diagnostics.
16. **DET-7** — every sanctioned trap site carries a one-line proven-dead
    justification.
17. **Memory pattern** — memory is RESERVED at startup, never while running;
    Program.ck declares how many instances of each actor exist. (Now the
    MANDATORY RULE in CLAUDE.md, owner's own hand, 2026-08-15.)
18. **`tests:` verdict form** — keep.
19. **.ckh headers for the four root units** — no carve-out; slice queued
    (owns the LiteralDSL module-private BROKEN cell).
20. **Backend lock B7** — RETIRED (superseded by the DET-6 slot model).
21. **Coherence key** — TypeArity[≤6] stands; the cells are the truth.
22. **Units** — wanted; docs/units.md stays a live queued proposal.
23. **Parked worktrees** — actor-networking and proofs stay as reference for
    post-completion networking.
24. **Phase-out items** — deferred until phase-out activates (plan_phaseout §1).
25. **Test-cell store law** — the cell WIDENS; its size is the record Σ of
    what it stores; a store takes all of a value or refuses.
26. **`entry:` on capability cells** — admitted; value `test` only until a
    real entry needs more; old fn-main cells stay valid facts.
27. **Fit-or-error code** — E0715 shared, one law one code; ONE general
    question ("does this fit?") at every coercion site; lawful coercions
    DECLARED via `Coerce<From, To>` in CkLang (Convert stays explicit-only);
    design pass queued in docs/values.md.
28. **Narrowing on an unprovable fit** — REFUSED. No lossy operation exists,
    implicit or explicit; `(y band 0xFF)::u8` is legal because the mask makes
    the fit provable. Nothing truncates, anywhere, ever.
29. **Region store/load symmetry** — SYMMETRIC: a slot's value moves whole in
    both directions or the operation refuses; projection is SPELLED in
    source. (The named survivors died at 3d; the ruling binds whatever asks
    next.)
30. **Effect graph** — its own slice in ck_effects (machinery with two
    consumers is owned by neither). LANDED.
31. **Provider value injection** — Program.ck is the home; a provider is an
    ORDINARY actor; binding adds NO syntax (`Effect <- Provider` + the
    declared instance). Zero / >1 instances → #42's codes. LANDED.
32. **Test-body seam** — `call_indirect` via LC8; the 1:1 law holds. LANDED.
33. **Program.ck** — the root of DI and configuration; own slice. LANDED.
34. **Boot for fn-main apps** — Program.ck's semantics for EVERY app shape;
    entry is an entry, not a topology class; opt-in by declaration. LANDED.
35. **U1 door** — never certifies what it cannot see; the row set is the
    drive-to-0 ledger (unbounded_inventory, shrink-only).
36. **E0608** — a roster app exports its entry in the header (two-file law,
    no carve-outs); the diagnostic hands the author the exact line. RATIFIED.
37. **Provider call surface** — stateful op needs an instance receiver
    (E0508); re-cut at placement per #47.
38. **Instance key** — roster position (derives from the program's text);
    boot in roster order; a transient start consumes NO id. LANDED.
39. **Provider lifetime** — explicit kill by the run owner; any
    daemon/auto-stop/refcount shape is idle-quiescence renamed — rejected by
    name. LANDED.
40. **Actor call-stack Σ** — folded into plan_call_stack; until composed the
    region prints NOT COMPOSED, never 0 B; registered on DET-2.
41. **Door corpus collision** — per-app carrier ratchet: every carrier bears
    a justification naming the gap that retires it; shrink-only, asserted;
    admission CLOSED; test entries are priced (one law, no shadow language).
42. **Refusal-code mapping** — >1 declared → E0504 · zero or transient-only →
    E0505 · caller-without-receiver → E0508; one code never carries two
    facts; every shape is a cell. LANDED. (E0508 since re-cut: #47.)
43. **Declared-instance location is a COMPILE-TIME FACT** — RULED YES: the
    compiler places roster regions (the program is a record, instances are
    fields, one Σ-offset law); a location is a NUMBER THE COMPILER KNOWS,
    never a runtime handle to thread; handle-threading is ceremony around
    scaffolding, refused. Load-bearing in CLAUDE.md §1. LANDED for the test
    binary; generalized by placement (S3-scale).
44. **`Assert::true` → `Assert::is_true`** — OWNER VETO of the watcher's
    segment-widening: the literal owns `true` (one name, one meaning);
    widening withdrawn until a real consumer arrives; doctrine preserved:
    heads stay closed for the contextual set, names begin after `::`.
45. **Carrier re-attribution** — the six mock-parameter carriers name the
    effect-mock wiring slice; text-only; count stays 12. LANDED.
46. **plan_call_stack's nine decisions** (watcher; OWNER VETO WINDOW OPEN on
    (3)'s field deletion):
    (1) **SEAT model** (owner re-cut): every stack size is compiled — a
    receive's worst-case chain is ONE PLEX (frames at prefix-sum offsets);
    concurrency duplicates it per seat;
    `actor_size = header + sizeof(state) + Σ_R c(R) × (block + stack)`.
    Three levels of one Σ law: instances ⊃ seats ⊃ frames. Raise cell +
    trail are per-unit today, per-seat at parallel dispatch — re-present
    then.
    (2) **TRAIL** — LANDED (2c): capacity = the derived stack depth, one
    fold; appends are cell stores in the already-taken branch; zero
    happy-path instructions. DEBT, flagged 2026-08-15 against the MANDATORY
    RULE: the guard is proven dead only over the APP's modules — a stdlib
    raise chain can truncate the REPORT, so the guard is NOT proven dead
    until Stage 4 widens the fold or refuses unpriced raising chains.
    (3) **SPAN-ONLY** — LANDED (2c): SourceLoc/Frame are spans; no strings
    in the binary. `trait Error.stacktrace` DIED BY DELETION (vetoable —
    a veto restores it with a derived capacity); the LOCKED docs still
    narrating four fields are the owner's to amend.
    (4) **REPORT** — CkLang content, Rust walker; Bootstrap's reason-0
    despawn lie is a MANDATORY same-slice fix (→ #50).
    (5) **ORDERING** — STACK lands model/law/report; P5 re-expresses the
    laws in CkLang, numbers unmoved; graph algorithms stay Rust mechanism.
    (6) **FRAME HONESTY** — Stage 1 LANDED: 193/785 fns declare a frame
    SMALLER than emitted (worst 80 B) — `declared >= emitted` is NOT green;
    shortfall ratchet ships; the ratchet reaches zero ONLY under (ii)
    own-the-frame (the record law for frames), which is SCHEDULABLE NOW
    (plan_call_stack §2.4 has the numbers). A ratchet whose end state is
    unscheduled is a ceiling — scheduling (ii) is the open action.
    (7) **PROOF RANGE** — E0761+ contiguous from E0760.
    (8) **GUARD** — check-and-raise shape (#28 untouched); final at assert.
    (9) **Program.ck** — MOOT, landed.
    Stage-0 condition: every Stage-0 cell RE-PROBES at tip.
47. **E0508 re-cut** — (a): the Supervisor is rostered, therefore PLACED by
    the same Σ (Bootstrap.ck is the text; the root is field 0); the
    forwarder takes the operation's own parameters and nothing else; E0508's
    fact restated at the builder. LANDED (slice-sup-placement). Measured at
    landing: E0508's firing set is EMPTY. -> RULED (watcher, standing
    delegation, 2026-08-15): the code STANDS as the fail-CLOSED guard — an
    un-seated forwarder's placeholder is a zero address, so deletion trades
    a refusal for a wild read; it retires when placement covers everything,
    exactly as its named trajectory says — never a zombie code.
48. **Rostered+dynamic mix** — (i): REFUSE at check (a rostered type may not
    also be dynamically spawned until placement covers everything). Code from
    the E07xx family, picked and celled at the implementing slice; the
    diagnostic names the spawn site AND the roster line; ledger admission
    CLOSED; placement retires or generalizes the refusal.
49. **M1: CONDEMNED_ALLOC_SITES +1 for ml_othello?** — REFUSED AS MALFORMED
    (owner: "give me the real answer and do not work around"). The +1, the
    Int rewrite, and the park were all workarounds around one defect: the
    compiler does not yet compute the RESULT SLOT of temporaries — every
    producing expression lowers through runtime acquisition. THE RULING: the
    table NEVER grows; TEMPORARIES PLACEMENT leads the queue (its endpoint:
    Arena::alloc has no caller, Arena.ck deletes whole, all 392 sites
    retire — plan_determinism's own retirement); S2 landed by extraction
    (dc5c4003); 324f22d2 held as the placement-era reference (its Concat
    impl never returns); the 3 ml_othello ratchet reds STAY RED, pinned to
    the placement slice — honest migration state, never blessed. The
    MANDATORY RULE entered CLAUDE.md the same day, owner's hand.
50. **The raise cell** — RULED (a), home made binding (watcher, standing
    delegation; OWNER VETO WINDOW OPEN): the raise cell IS a declared CkLang
    record, placed by the one Σ-offset record law, fields read by ordinary
    field law — no accessor magic, no address threading. Its home is ITS
    UNIT'S record (per-unit today, per-seat at parallel dispatch per
    #46(1)), NEVER one global program field — that would rebuild the ambient
    global this kills. Bootstrap's kill reads the CRASHED instance's field
    at compile-time constants: `Meta::despawned(1, <crashed>.raise.reason)`
    is pure .ck. Riders: placement follows the DECLARATION, never the entry
    file's name; reproducible_emit gates (an untouched composition changes
    by zero bytes); CRASH_ACTOR's dodge-pin freed in the same slice family;
    probes become cells in the same commit (Probe B pins reason 2, Probe A
    pins 0; raise.rs's false comment dies with Bootstrap.ck:63);
    Rust-negative landing (raise_cell::SYMBOL + two `cell: usize` params
    deleted, L3 deltas reported).

## Open

(none — owner veto windows remain open on #44 doctrine, #46(3), #50;
#54 and #55 RULED 2026-08-15, see their entries)

51. **Ordering: the stack phase has hit the placement wall — close it at its
    honest position, or hold it open?** (Asked by the stack-phase
    orchestrator, 2026-08-15.) Position on slice-stack-3 (d5bf6a44, all
    gates green at targeted scope): 3a crash-is-never-exit-0 · 3b the trail
    on the meta stream, CkLang-framed, driver-rendered · 3c the actor path
    machine-asserted honest (ActorCrashed + reason-2 + zero frames).
    Stage 3's LAST kill (Bootstrap.ck:63's reason-0 lie, #50 ruled (a)) is
    BLOCKED, probed not assumed (0 container runs, 1 sizes probe, tree
    clean): (1) `trail: List<Frame, n>` cannot be spelled without the
    bootstrap's arena-backed List interim — a runtime Alloc, the inversion
    of #50's purpose and a condemned +1 that #49 forbids; (2) the only
    unit with a non-zero trail (freestanding main) has NO plex row —
    placement.rs builds rows for roster actors + Supervisor only; (3) a
    hand-written stdlib page has no settled-placement channel, and a
    per-name seat is forbidden. Forcing it lands ~+several hundred Rust vs
    ~120 deleted — r5-negative is impossible today. THE PREREQUISITE is
    the MANDATORY RULE's own sentence ("we reserve person plexes for
    potentially every list item... allocated on bootstrap, never at
    runtime"): the inline List reservation law — RecordLayout of a
    declared List<T,N> field = descriptor + N×stride at a compile-time
    offset, position initialized to the field's own offset, no
    ExprKind::Alloc — the fully-static corner of the placement work #49
    already moved to the front of the global queue; plus, separately, a
    freestanding-main plex row. Asking: (a) CLOSE the stack phase now —
    merge slice-stack-3 into wip_v2 at d5bf6a44 with the kill pinned in
    plan_call_stack.md as residue gated on the placement family (#50
    stands, executes when the law lands); the placement family proceeds
    next as the one global front-of-queue both branches need; (b) HOLD the
    stack phase open — land the inline-reservation law + freestanding
    plex row + #50 (i)/(ii) all on slice-stack-3 before merging (bigger
    unmerged surface, same total work); (c) other ordering (name it).

  -> #51 RULED (a) (watcher, standing delegation, 2026-08-15; owner may
  veto): CLOSE the stack phase at d5bf6a44. The decisive law is #30's
  ownership shape: the inline List-reservation law now has TWO consumers —
  this phase's trail and the soundness phase's producer retirement (#49) —
  and machinery with two consumers lands owned by neither; holding it
  inside slice-stack-3 (option b) puts shared, high-blast-radius work on
  one phase's branch while the other blocks on it. (b) also grows the
  unmerged surface across exactly the kind of prerequisite that causes
  merge drift. The wall was PROBED, not assumed, and honestly priced
  (r5-negative impossible today: ~+hundreds Rust vs ~120 deleted) —
  forcing it would violate #49 by the inversion the question names.
  Riders: r1 — the residue pin in plan_call_stack.md names its GATE (the
  placement family) and cites #50 as standing law, never a soft TODO;
  #46(4)'s same-slice mandate for the reason-0 lie TRANSFERS, its new home
  is the first placement-family slice that touches the raise cell. r2 —
  the freestanding-main plex row is placement-family scope by the same
  sentence that placed everything else: a unit is a unit, nothing is
  special; a freestanding main gets its row by the one law, never a
  per-name seat. r3 — the placement family's first slice is the
  fully-static corner the question isolates (RecordLayout of a declared
  List<T,N> field = descriptor + N×stride at a compile-time offset,
  position = the field's own offset, no ExprKind::Alloc) — it unblocks
  BOTH phases and touches no dynamic case. r4 — merge discipline per
  handoff: verify base first, counts to tree truth at the merge, the
  phase's one full test-rotate at close; the soundness phase-close later
  rebases over this merge as already recorded.

52. **The `Alloc<Ctx>` marker effect** (surfaced by the docs sweep,
    2026-08-15): docs/effects.md:19 lists it as an implicitly-raised marker
    effect and :75 puts `Alloc<_>` in the always-permitted capability set —
    i.e. any fn may touch memory acquisition. Against the MANDATORY RULE
    (+#17: reserved at startup, never while running) a per-fn Alloc row has
    no lawful runtime referent.

  -> #52 RULED (watcher, standing delegation, 2026-08-15; owner may veto):
  **the effect follows its operations.** `Alloc<_>` is REMOVED from the
  always-permitted set — an always-granted capability that no correct
  program may exercise at runtime is a standing contradiction, and a row
  that can never lawfully fire is dead surface. Until the placement family
  lands, the marker is IST scaffolding over the condemned seam (labeled,
  never SOLL); at #49's endpoint the alloc surface has no caller and the
  marker dies with `Arena.ck` — it must not linger as a zombie row (the
  #47 zombie-code law applied to an effect). If the placement design pass
  finds a real boot-time referent (the one startup reservation), that is a
  NEW question presented then, not a survival of this row.

53. **The stdlib earns its home — ratify plan_stdlib.md's three edges.**
    (Asked by the orchestrator, 2026-08-15; the owner's promotion law —
    "a module NEVER moves with its debt; what stays IS the task list" —
    is already binding and is the plan's center; these are its edges.)
    (1) Promotion clause 3: does a COMPILER-SIDE interim serving a module
    block its promotion? Concretely: List.ck's text is condemned-clean but
    its semantics ride ck_lower's alloc interim (the element buffer is one
    ExprKind::Alloc). Under "never moves with its debt" read honestly, the
    debt is List's even though Rust holds it — so List.ck stays in staging
    until the placement family retires the interim. Confirm or correct.
    (2) The migration mechanism: a two-root load (promoted root first,
    staging fallback), where a module existing in BOTH roots is a load
    ERROR — scaffolding that dies whole when the staging pin list empties.
    Sanctioned? (3) The speedup: NOT a linked stdlib.o (separate
    compilation contradicts the whole-program proofs — Σ-offsets, per-unit
    trail capacities, generic stamping over app types, coherence over app
    impls); instead a serialized post-check SNAPSHOT of the stdlib's
    app-independent front half (the load_project_resumed first step),
    hash-keyed, with reproducible_emit extended cached-vs-fresh
    byte-identity as the LANDING gate. Approved to plan into P2?
    Inventory for the record (M1 register rows today): Meta 16 ·
    Prelude 13 · Clock 7 · Bytes 4 · Test 4 · Time 4 · Types 3 ·
    RouteParser 2 · Arena 1 · Mailbox 1 · Ring 1 — plus retirement-named
    Alloc.ck/Arena.ck (never promote) and the List nuance above.

  -> #53 RULED, all three edges (watcher, standing delegation, 2026-08-15;
  owner may veto). (1) CONFIRMED — clause 3 stands: SEMANTICS-clean is the
  bar, text-clean is a grep artifact. List.ck's element buffer is one
  ExprKind::Alloc in ck_lower; promoting it would launder the debt out of
  the task list the staging directory exists to BE. The debt is List's
  wherever it is held ("a module never moves with its debt" read honestly);
  Rust holding it makes it invisible to a .ck grep, so RIDER: an
  interim-blocked pin row NAMES its Rust-side interim as the justification
  (allow-list law — every pin carries its reason), and the placement
  family's retiring slice ends with the promotion (P∞'s own sentence).
  (2) SANCTIONED — the two-root load with duplicate-as-ERROR. A module in
  both roots is one name with two meanings (#44's law at module scale);
  refusal is the standing prior (#48: wrong refusals cost a re-present,
  wrong tolerances compound). The mechanism is scaffolding and DIES WHOLE
  with the last promotion — the closing slice deletes the fallback root,
  the two-root loader, and the pin list in one motion; a two-root load
  that outlives its migration is a workaround wearing a mechanism's name.
  BINDING: the duplicate refusal, the shrink-only pin list, and the
  "no M1 row under src/cklang/stdlib" invariant are error-level and land
  in the SAME slice that creates the promoted root (P1) — never later.
  (3) APPROVED TO PLAN into P2 — the snapshot, not the linker. The plan's
  own refusal of stdlib.o is correct and is the record: separate
  compilation contradicts the whole-program proofs (Σ-offsets, per-unit
  trail capacities, generic stamping over app types, coherence over app
  impls) — that sentence is SOLL, cite it against any future "just link
  it" proposal. The snapshot passes the rule because it cannot lie
  undetected: hash-keyed only (no timestamps, no "probably fine"),
  cached-vs-fresh BYTE-IDENTITY as the landing gate and a STANDING gate
  thereafter (reproducible_emit's extension stays, not a one-time check).
  RIDERS: the snapshot is derived state, never truth — regenerable at
  will, divergence is a red gate never a fallback; it lives as a build
  artifact outside both stdlib roots; P2 lands only after P1 (the hash
  keys on the promoted root). Inventory recorded as stated; Alloc.ck /
  Arena.ck never promote — they die in staging (#49's endpoint).

54. **Does P2's snapshot become the first-class provable library artifact —
    the C#-assembly shape (checked HIR + proven facts: types, effect rows,
    bounds, size attributes, generic templates; hash-identified; includable
    at any time; final lowering always whole-program at the consuming
    compilation) — with runtime loading, JIT, and reflection refused?**
    (Owner's own direction, 2026-08-15: "the C# route — a provable DLL we
    can include at any time." One decision; yes amends plan_stdlib.md §5
    law 3 from internal cache to artifact format.)

  -> #54 RULED (owner, 2026-08-15; recorded by the orchestrator at the
  owner's direction): YES to the provable library artifact — the
  C#-assembly SHAPE, never its runtime. The artifact carries checked HIR
  plus its proven facts (types, effect rows, bounds, size attributes,
  generic templates), hash-identified, includable at any time. **NO JIT,
  EVER. CkLang is deterministic ON PURPOSE, and THE COMPILER IS
  EVERYTHING**: all code generation happens at the consuming compilation,
  whole-program — generic instantiation over app types, Σ-offsets,
  per-unit trail capacities, coherence — nothing is decided at run time.
  No runtime loading, no reflection, no runtime codegen of any kind: the
  artifact is an input to COMPILATION, never to execution. Amends
  plan_stdlib.md §5 law 3: the P2 snapshot is v0 of this artifact format;
  the standing cached-vs-fresh byte-identity gate is unchanged and applies
  to the artifact exactly as to the snapshot.


55. **The frame-shortfall inventory: which REAL solution — the fold covers
    the machine, or the compiler owns the frame?** (Rewritten by the
    orchestrator, 2026-08-15 — the first filing offered raising the ratchet
    with named debt; the owner rejected it on sight and was right: that
    maintains debt, and the gate's own sentence already commands the law —
    "make the declared fold cover what it missed, never lower the
    measurement." No ratchet moves upward, ever.) Facts: 3b's reporter fns
    push the measured shortfall 193→331 (ratchet 200); every row is the
    fold's known blindness to machine costs (callee-saves, outgoing call
    areas, spills), zero regressions in existing fns. The one decision,
    both arms real solutions ending at shortfall ZERO and the inventory
    DELETED: (i) the fold gains the target's call-ABI model — a
    deterministic conservative cover (saves + outgoing area + spill bound)
    so declared >= emitted becomes provable pre-emit; the reconcile gate
    flips direction (declared < emitted is an ERROR, over-cover is
    reported); or (ii) own-the-frame now (plan_call_stack §2.4's named end
    state, pulled forward): the declared number IS the measured layout —
    one truth, shortfall structurally impossible, the fold retires into
    the readback. (i) keeps the number derivable from source before emit
    (the Dijkstra bar) at the cost of over-approximation in the footprint;
    (ii) is exact but makes the footprint number an emission artifact.
    Whichever is ruled lands IN THIS PHASE — the phase does not close red.
  -> #55 RULED (i-exact) (owner, 2026-08-15; drafted by the orchestrator
  at the owner's direction). The declared fold is the LAW and the
  measurement is its CHECK, and the contract between them is EQUALITY.
  The fold gains the target's machine-cost model (callee saves, outgoing
  call space, spills) not conservatively but EXACTLY: for every fn the
  compiler emits, declared == emitted, both directions, error-level, per
  emission. An under-cover is a wrong proof; an over-cover is ALSO a wrong
  proof — there is no slack, no slack report, no "driven down later". A
  mismatch means the fold does not yet understand a shape the machine
  produced, and the ONLY exit is extending the fold in that same slice —
  code whose frame the fold cannot derive exactly does not land. The
  shortfall inventory, its ratchet, and the byte-pinned reconciliation
  table are all DELETED — replaced by the standing equality gate in all
  three layers (test, pre-commit path, rotate). A toolchain change that
  moves machine frames goes RED by design: a frame that moves without the
  fold knowing is precisely what this gate exists to catch. (ii) is
  REFUSED flatly: a measured number is an observation, not a law;
  measurement never becomes the truth source, and P5's CkLang
  re-expression of the fold ("the numbers must not move") stays the end
  state — equality is what makes that re-expression provable when it
  lands. This phase ends when equality holds across the corpus: shortfall
  zero, inventory gone, gate standing. The 331 current violations are the
  slice's WORK-LIST, never a number to be pinned.

56. **Does EMISSION OBEY THE FOLD — every value whose live range crosses a
    call placed in its frame-plex slot (an explicit stack slot laid out by
    the Σ-offset law, stored before / reloaded after the call), so the
    machine frame becomes align16(plex) + outgoing-args — both exact
    functions of source — and declared == emitted is STRUCTURAL?**
    Facts (equality agent, ONE container-free probe over all 993 emitted
    fns, frame law verified zero-residual): machine frame = callee-saves +
    explicit slots + spills + outgoing; saves/spills are regalloc2's free
    choices — two source-identical Meta.ck fns differ by 16 B of spill —
    so any fold reproducing them is fitted to the allocator, i.e. the
    measurement wearing the fold's name, which #55 refused. Under
    "emission must not change" (the orchestrator's operational constraint,
    NOT the ruling's), i-exact is UNREACHABLE. The true work-list under
    exact equality is 839/993 rows (331 short + 508 over). 93 corpus fns
    already have calls and a ZERO machine frame — the target shape exists.
    THIS IS #49's TEMPORARIES PLACEMENT arriving at the frame: the slot
    the compiler computes, the MANDATORY RULE's own sentence made machine
    truth. PRICE, stated honestly: every emitted byte moves
    (reproducible_emit + sizes_pin re-pin wholesale); locals stop living
    in registers across calls; codegen blast radius — a staged slice of
    its own. PREREQUISITE PROBE (CLAUDE.md §3, before any commitment):
    force one fn's call-crossing values through stack slots and read back
    clobber_size == 0. YES → the #55 slice becomes [probe → placement
    lowering → structural equality gate → inventory/ratchet/pins deleted].
    NO → name the alternative that is neither fitted-to-regalloc nor
    measurement-as-truth.
