# questions.md — owner rulings, by number (COMPRESSED 2026-08-14 at the owner's direction)

Protocol: the orchestrator writes a numbered question; the owner (or the watcher
at the owner's direction, owner may veto) answers inline; the ruling is the law
and code/commits cite it as #N. This file is the ruling record, not a design
doc — design lives in docs/. Full deliberations live in git history
(pre-compression file: the parent of the compressing commit).

## Ruled

1. **TypeRef (grammar D6)** — YES: a const-only value denoting a type is
   admitted (Region/address_at precedent). Grammar S4 + structural Σ ungated.
2. **Capture records** — spans/indices into source, never inline recursive
   records.
3. **Effect rows** — docs/effect-rows.md RATIFIED: two-sided row law; every
   effect declared on the `fn`; every declared row used; an untrapped effect
   error is a lawful runtime exception — no root catch-all; crash reports the
   call stack correctly (REF: STACK). E0413 enforcement is its own slice.
4. **Assert roster** — check (condition) · is_true (boolean; renamed from
   `true` by the owner, 2026-08-14 — see #44) · equal(a: T, b: T, message) —
   value equality only. guard → #5. LANDED (slice 3d): `is_true` is declared in
   `Assert.ck` and lowered by the assert tier as `check` — one operation, one
   lowering, zero parser edits.
5. **guard** — gated on plan_call_stack (no stack/call-site model yet; that
   lands first). REF: STACK.
6. **Grammar P3** — CONFIRMED: parse engine stays Rust, content-free.
7. **Grammar P4** — literals/literal expressions MAY size-resolve during parse
   (fewer runs = faster compiler).
8. **Grammar P5** — REF: STACK.
9. **Sized trait** — element-count (String<N>/List<M>), distinct from memory
   size; open to a rename.
10. **Units law** — §1.2 stands: leaves declare bits, .size is bytes, Σ in
    bits rounding at storage boundaries; sub-byte addressing out of scope.
    Reporting always prints an explicit B suffix; .size → DataSize queued on
    units.
11. **Sum tag** — DERIVED (sizeof<usize>); per-data adornment only when a real
    program needs compression.
12. **ClifRepr::of_leaf** — stays Rust for now; remove when it bites.
13. **Determinism door staging** — check error first, drive to 0, THEN hard.
14. **Tick-table bound** — derived from statically enumerable registration
    sites.
15. **E07xx** — the new "proof family" of diagnostics.
16. **DET-7** — every sanctioned trap site carries a one-line proven-dead
    justification.
17. **Memory pattern** — memory is allocated at startup, never while running;
    Program.ck declares how many instances of each actor exist.
18. **`tests:` verdict form** — keep.
19. **.ckh headers for the four root units** — no carve-out; slice queued
    (owns the LiteralDSL module-private BROKEN cell). "Exceptions are what
    kill projects."
20. **Backend lock B7** — RETIRED (superseded by the DET-6 slot model).
21. **Coherence key** — TypeArity[≤6] stands; the cells are the truth.
22. **Units** — wanted ("what makes arithmetic correct instead of ok");
    docs/units.md stays a live queued proposal.
23. **Parked worktrees** — actor-networking and proofs stay parked as
    reference for the post-completion networking work.
24. **Phase-out items** (Cranelift FFI shape, Lower.ck, LOC ratchet budgets,
    Operators.ck copies) — deferred until phase-out activates.
25. **Test-cell store law** — the cell WIDENS and its size is COMPUTED from
    what it stores (Σ of field sizes — the same law as every record); a
    hand-asserted SIZE constant is DET-4's family; narrowing a value crossing
    a boundary is silent truncation, rejected outright. A store takes all of
    a value or refuses.
26. **`entry:` on capability cells** — (a): admitted, own small slice; value
    `test` only until a real entry needs more; old fn-main-pinned cells stay
    valid as facts.
27. **Fit-or-error code** — share E0715, one law one code. Owner refinement:
    the law is ONE general question ("does this fit?") for every coercion;
    lawful coercions are DECLARED via a Coerce<From, To> trait (Convert stays
    explicit-only); design pass queued in docs/values.md Open.
28. **Explicit narrowing on an unprovable fit** — (a) REFUSED. No lossy
    operation exists, implicit or explicit; `(y band 0xFF)::u8` is legal
    because the mask makes the fit provable (checker derives value ranges
    from band/mod). Nothing truncates, anywhere, ever.
29. **Region store/load symmetry** — SYMMETRIC, ruled now, enforced after 3d:
    one law, two doors — a slot's value moves whole in both directions or the
    operation refuses. Projection must be SPELLED in source. No new partial
    load meanwhile. (3d recheck 2026-08-14, AT LANDING: **MOOT for the named
    survivors** — `Test::head()` / `Test::entries()`, the two `-> Region`
    one-word loads over a whole-`Region` store, were DELETED with the test
    cell. No partial load survives in `ck_lower`: `arena_cell` moves the whole
    two-word `Region` in both directions, `raise_cell` is one word in both.
    The ruling still binds for whatever asks next.)
30. **Effect graph** — its own slice BEFORE 3b, in ck_effects (machinery with
    two consumers never lands inside one consumer's slice). LANDED.
31. **Provider value injection** — Program.ck is the home; a provider actor
    is an ORDINARY actor (nothing is special): declared count, boots under
    the root Supervisor, ends only by the three explicit kills. Binding adds
    NO syntax: config's `Effect <- Provider` + the declared instance IS the
    instance. Zero or >1 declared instances → E0504/E0505 family (see #42).
32. **Test-body seam** — widen `call_indirect` via LC8 (the real signature is
    still one machine instruction — the 1:1 law holds; `() -> ()` was a
    byte-constant in signature clothing). A non-test 3b subset MAY land with
    ZERO test-path shims; it does not unblock 3d. LANDED (LC8 + 3b).
33. **Program.ck** — its own slice before 3b-general; "the root of our DI and
    configuration" (owner, live). QUICK = minimal roster only; DIRTY never
    means a law broken. LANDED (items 1+2; 3+4 landed with 3b commit 2).
34. **Boot for fn-main apps** — Program.ck's declared semantics, executed by
    Bootstrap.ck, for EVERY app shape; entry is an entry, not a topology
    class; opt-in by declaration (no roster → byte-identical to before).
    Deleted the `spawn Main::Main` special case. LANDED.
35. **U1 door composition** — (a) the door must never certify what it cannot
    see. (a1) cross-module edge drop was a BUG — fixed first, false proofs
    retracted (LANDED). (a2) actor call-stack Σ — superseded by #40. (b)'s
    row set is not the door but IS the drive-to-0 ratchet ledger
    (unbounded_inventory, shrink-only).
36. **E0608** — RATIFIED: a roster-declaring app exports its entry in the
    header (two-file law, no carve-outs); the diagnostic hands the author the
    exact header line. "The author spells nothing" is scoped to the
    instance-to-effect binding only.
37. **Provider call surface** — (b): a stateful provider operation needs an
    instance receiver; in the runtime-handle world receiver context exists
    only inside the actor substrate (`c.sup`), and a free fn calling one is
    refused (E0508). The `Tally::note(n)` lowering (must_base by
    roster-position id) is ratified. NOTE: #43's placement ruling changes the
    substrate — once declared-instance locations are compile-time facts, the
    call-surface law is re-cut at that slice (E0508's scope narrows);
    re-present then, do not silently revise.
38. **The instance key** — roster position, BECAUSE it derives from the
    program's own text (declaration order); boot in roster order, mint only
    grows. A transient start consumes NO id (wrong-instance DI would be a
    miscompilation). LANDED (3b commit 1).
39. **Provider lifetime** — explicit-kill-by-the-run-owner IS the sanctioned
    shape; no new law. Test::run kills the Assert instance after reporting; a
    server kills at shutdown or runs forever (correct). Standing tell: any
    daemon flag / auto-stop-on-idle / refcount / "background" class is
    idle-quiescence under a new name — rejected by name. LANDED (slice 3d):
    `TestBootstrap::finish` reads the tally and then calls `Verdict::halt`,
    an ordinary operation whose body is `stop()`.
40. **a2 (actor call-stack Σ)** — fold into plan_call_stack (receive↔mailbox
    join + arena-root marker are flow-of-execution modeling, the embargoed
    class); rides its first slice. Sound subset REFUSED. Until then the actor
    call-stack region NEVER prints 0 B — it prints NOT COMPOSED
    (→ plan_call_stack); registered on DET-2's retirement note.
41. **Door corpus collision** — (ii): the per-app carrier ratchet — #13's
    drive-to-0 applied per app. Three binding clauses: every carrier bears a
    one-line justification naming the gap that retires it; shrink-only with
    the count asserted in the architecture suite; admission CLOSED. Test
    entries ARE priced (a test binary is a program; one law, no shadow
    language) — the test-entry carriers join the same ledger.
42. **Refusal-code mapping** (verified no-veto) — >1 declared instance →
    E0504 (unbroken tie) · zero, or sole-but-transient → E0505 (cannot
    service; defining sentence restated at the builder, rider r1) ·
    caller-without-receiver → NEW E0508 (#37(b) stated as itself; E0503
    means "no provider", E0508 means "wrong caller position" — one code
    never carries two facts). All four shapes are cells in the implementing
    commit (rider r2). LANDED (3b commit 2).
43. **Declared-instance location is a compile-time fact** — LANDED for the
    test binary (slice 3d, 2026-08-14): the run's aggregator is rostered by the
    stdlib's own `Program.ck`, placed by the one Σ, started by
    `TestBootstrap.ck`, and reached from any depth by the generated forwarder's
    three settled constants. RULED YES (owner,
    2026-08-14). Plainly: to send to an actor you must know where its
    mailbox is; in the finished language the compiler placed every slot, so
    a declared roster instance's location is a NUMBER THE COMPILER KNOWS —
    never a runtime handle to thread through frames. The bootstrap's
    per-actor mmap is scaffolding, not the language (the realization is now
    load-bearing in CLAUDE.md §1). Therefore: the compiler places
    boot-roster regions, starting now, generalized by sizes S3 (the
    mechanism is generic — declared instances at compiler-computed offsets;
    never an Assert-only special case). This unblocks 3d: the test binary
    gets a boot phase, the Assert instance is rostered at a computed
    location, `Assert::check` at ANY depth sends to that constant.
    Handle-threading (the old #37(a) route) is refused as ceremony around
    scaffolding. Named prerequisites, each its own slice: compiler-placed
    roster regions · the test binary's boot · the
    WithMutTarget/MixedArmValues codegen gap (Assert handlers are
    `state with mut` bodies). Consequence to re-present at the placement
    slice: E0508's scope (#37) narrows for rostered providers.
45. **Carrier re-attribution** (verified no-veto + header rider) — the six
    mock-parameter carriers name the effect-mock wiring slice, not 3d/LC8;
    text-only, count stays 12. LANDED (d1faa73e).

44. **`Assert::true` → `Assert::is_true`** — OWNER VETO of the watcher's
    widening ruling (2026-08-14): a `true` fn violates one-name-one-meaning
    (docs/principles.md) — the literal owns the name. `not`/`receive`
    earned contextual status by NECESSITY (the trait/desugar fn IS the
    operation); Assert's op has no such necessity, and `is_true` is an
    ordinary snake_case identifier. The op is RENAMED; the roster (#4) is
    check / is_true / equal. The path-segment widening is WITHDRAWN as
    speculative — its only consumer was the colliding name, and surface is
    admitted only when a real consumer needs it (#26). Zero parser edits;
    3d's planned name_slot.rs line is dropped. Preserved as grammar
    doctrine for whenever a real segment-widening consumer arrives: heads
    stay closed for the contextual set (`true::Bool` is the literal with a
    coercion turbofish, never a path); names begin after `::`.

46. **plan_call_stack's nine decisions** (ruled by the watcher at the owner's
    direction, 2026-08-14; owner may veto; markers flip on implementing
    commits):
    (1) STACK TERM — RE-CUT BY OWNER (2026-08-14, vetoing the watcher's
    max_R): the SEAT model. Compilation decides every stack size — each
    fn's frame and its call depth are compile-time facts, so a receive's
    whole worst-case chain is ONE PLEX (activation records at prefix-sum
    offsets; there is no runtime stack, only the record law applied to
    execution). Concurrency DUPLICATES that plex at a concurrency offset:
    seat k of receive R = block_size(R) + stack_size(R) at k × seat_size.
    actor_size = header + sizeof(state)
               + Σ_R concurrency(R) × (block_size(R) + stack_size(R)).
    Run-to-completion stays the per-seat EXECUTION law (no stack switching
    within a seat) — it was never a license to share stack memory across
    seats: sharing makes a seat's memory depend on other seats ("and then
    it depends", rule 4). All seats are priced now, so future parallel
    dispatch is a scheduler change with zero memory-law change.
    docs/sizes.md:72-74 ("call slots ... identically shaped frames") was
    NEVER stale — it describes this model; the watcher's correction of it
    is WITHDRAWN. The program is one nested record, three levels of one Σ
    law: instances at placed offsets (#43) ⊃ seats at concurrency offsets
    ⊃ frames at prefix-sum offsets. Everything falls out of compilation.
    Forward note for the parallel-dispatch day: the raise cell and the
    trail (ruling 2) are per-unit today; when seats run concurrently they
    become per-seat fields of the seat plex — re-present then.
    (2) TRAIL: option (c) CONFIRMED — LANDED 2026-08-14 (plan_call_stack
    Stage 2c). The cell carries TRAIL_DEPTH + capacity x 48 B of frames; the
    appends are ordinary cell stores in the branch the post-call check already
    emitted; the capacity is 2b's `trail_depth` read through
    `sizes::loaded_trail_capacity` — one fold, two callers. Actor units and
    unprovable chains get 0 (every append compiled away), which is Stage 4's
    to raise. The guard is proven dead over the graph the capacity was folded
    from and says so at the emission site — over the APP's modules only, so a
    chain through a stdlib raise can still truncate the REPORT (never the
    memory), and that widening rides Stage 4 with the actor roots. — written in the propagation check's
    already-emitted taken branch; zero happy-path instructions; no new floor
    leaf (Floor::store at address_at); the trail is a Ring whose capacity =
    derived max depth = the stack's own number, computed once; Ring's
    full-raise becomes a proven-dead backstop carrying #16's one-line
    justification; List<Frame, 64>'s magic 64 dies in the same slice.
    BINDING CONDITION: Stage 2 commits NO capacity until the call_indirect
    edge is probed at tip — post-LC8 the declared IndirectSig names targets,
    so the graph either prices indirect edges from it or indirect calls are
    refused on raising paths. A capacity over a graph with invisible edges
    is a magic number wearing a derivation.
    (3) SPAN-ONLY: CONFIRMED — LANDED 2026-08-14 (plan_call_stack Stage 2c).
    OWNER-VETOABLE POINT: `trait Error`'s `stacktrace` field DIED BY DELETION
    rather than gaining a derived capacity — a fixed stdlib page cannot spell
    a per-program bound, and the trail now lives in the raise cell. A veto
    restores the field with a derived-capacity design instead. The docs that
    still narrate four fields (docs/errors.md, docs/stdlib/type_err.md,
    docs/decisions/decisions-error-and-type-model.md — LOCKED) were NOT
    amended by the slice: amending a locked decision is the owner's. — SourceLoc {file, start, end: u32}, Frame
    {fn_site, call_site}; String fields deleted; the reader derives
    names/lines (it holds the source); no strings in the binary — a name
    table is bytes serving a path that must never run, and span-only is
    what keeps reproducible binaries honest. Types.ck's headers and the
    E0718 BROKEN cell move with it (two-file law, #19).
    (4) REPORT: CONFIRMED — format is CkLang content (Rust keeps the
    walker/append: lowering = mechanism); frames emit as repeated
    fixed-offset CrashFrame records (Meta.ck's own encoding law), then
    ActorDespawned{Crashed}. NOT PROPOSED, MANDATORY IN THE SAME SLICE:
    Bootstrap.ck:46's unconditional reason-0 despawn is a defect (the
    observable substrate reports the opposite of what happened), and
    raise.rs:18-21's false "Supervisor.ck has already recorded" comment
    dies with it.
    (5) ORDERING: CONFIRMED — STACK lands model/law/report and wires the
    existing Rust fold; P5 later re-expresses the LAWS (frame composition,
    cycle pricing) in CkLang with numbers unmoved, Stage-1 gate as the
    acceptance test; graph algorithms (Tarjan, longest path) stay Rust —
    content-free mechanism. The #30 shape: machinery with two consumers
    lands owned by neither.
    (6) FRAME HONESTY: CONFIRMED — (i) reconcile-and-gate now
    (declared_frame >= emitted_frame, error level, three layers), (ii)
    own-the-frame as end state; (ii) is the record law arriving for frames,
    #43's shape — the compiler owns the layout, Cranelift keeps only its
    spills. Rider: the gate also REPORTS the per-fn delta, so padding is
    measured, never invisible.
    LANDED 2026-08-14 (plan_call_stack Stage 1): the plex is
    `ck_types::frame_layout`, the readback is Cranelift's own
    `frame_to_fp_offset`, the gate is `ck_driver/tests/frame_reconcile.rs`
    over `tests/frame_pin/`. The measurement the rider asked for: over 785
    emitted fns, 193 declare a frame SMALLER than the machine's, worst 80 B.
    So `declared >= emitted` is NOT green today; the gate ships as a
    byte-pinned per-fn table plus a shrink-only shortfall ratchet, because
    the two missing terms — the ABI region (callee-saves + outgoing args) and
    spilled temporaries — are not closable by any source-level fold Stage 1
    can defend (a one-word-per-Floor-node proxy closes them with a MINIMUM
    MARGIN OF ZERO, i.e. by coincidence, and was measured then rejected).
    The ratchet reaches zero under (ii). OWNER: (ii) is now schedulable with
    the numbers in hand; plan_call_stack §2.4 carries them.
    (7) PROOF RANGE: E0761+ for stack proofs (E0760 became the door since
    the plan was probed); the proof family is the contiguous block from
    E0760 up.
    (8) GUARD: direction CONFIRMED — a synchronous compiler-lowered narrow
    whose failure raises with a complete trail (check-and-raise is the trap
    law's shape, not a lossy coercion — #28 untouched); ruled finally in
    the assert slice.
    (9) PROGRAM.CK: MOOT — landed (#33/#34); Stage 4 reads the real roster,
    and with the placement slice it is what retires #40's NOT COMPOSED for
    composed actors.
    STAGE 0 CONDITION (binding, before dispatch): the plan's §1 was probed
    five landings ago at 1e66d974 and at least two IST claims are stale
    (§1.9 "Program.ck does not exist" is now false; §1.3's "check is clean
    on unbounded recursion" predates the E0760 door and may now be false
    for entry-reachable chains). EVERY Stage-0 cell re-probes at tip before
    it is written — a cell pinning a stale probe is a false fact in the
    single machine-checked store, the exact thing the matrix exists to
    kill.

## Open

(none — owner veto window open on #44 and #46)

  From the placement slice (orchestrator, 2026-08-14 — landed at ba1529e9; two follow-on rulings wanted):

47. **The E0508 re-cut (#37's queued consequence, now concrete).** With placement, a rostered provider's ADDRESS is a constant; the forwarder's
    `host` parameter survives for exactly one reason — `ck_sup(host)` reaches the Supervisor cell for the `must_base` LIVENESS probe. Candidates:
    (a) the Supervisor is itself rostered and therefore PLACED — the cell is a constant too, `must_base(<placed sup>, id)` needs no caller context
    at all; E0508 narrows to providers without placement; a free fn may call a placed provider's stateful op; the forwarder drops `host`/`ck_sup`
    entirely. Recommendation: (a) — it is #43 applied one level up, needs no new law, and restores P6-style arbitrary-depth reach for 3d.
    (b) liveness moves into the plex as a per-field word — rejects itself (a second liveness store beside the registry truth).
    (c) E0508 stands and 3d threads a receiver — the #37(a) ceremony #43 already refused.
    Cells that flip under (a): `a_stateful_provider_operation_needs_a_receiver` (E0508 → runs) + a free-fn-caller dispatch sibling; the E0504/E0505
    roster-shape refusals are unaffected.

48. **The rostered+dynamic interim (stated in the slice, needs a door or a debt entry).** A placed actor type's `stop` no longer munmaps; an actor
    that is BOTH rostered AND dynamically spawned would leak the dynamic instance's mapping on stop. No such program exists today and S3 outlaws
    the shape — but today the compiler ACCEPTS it silently. Options: (i) refuse the mix at check now (a rostered type may not also be dynamically
    spawned until S3 places everything) — my recommendation, it is the honest door and costs no existing program; (ii) record it as a tracked §1
    debt in handoff and let S3 retire it.

  -> #47 RULED (a) (watcher, at the owner's direction, 2026-08-14; owner may
  veto) — it is #43 applied one level up, and it was sanctioned in advance:
  #37's own note queued exactly this re-cut. The Supervisor is an actor and
  NOTHING IS SPECIAL: rostered, therefore placed BY THE SAME record law —
  if its cell is mmap-scaffolding today, placing it is part of the slice,
  never a hand-asserted constant. must_base(<placed sup>, id) then needs no
  caller context; the forwarder drops host/ck_sup whole. The free-fn caller
  is NOT ambient state returning: it SENDS to a declared instance whose
  location derives from the program's own text — declared in Program.ck,
  resolved at compile time, nothing hidden ("anyone can send to a declared
  instance because its location is a compile-time fact" — the #43 ruling's
  own words). (b) rejects itself (a second liveness truth). (c) is the
  refused ceremony. Riders: E0508's fact CHANGES — from "wrong caller
  position" to "stateful op on a provider placement does not reach" — so
  its defining sentence is restated at the builder (#42 r1's law: one code,
  one fact), and its trajectory is named now: when S3 places everything,
  E0508 retires — it must not linger as a zombie code. Cells flip as
  listed; E0504/E0505 untouched.

  -> #47 LANDED (slice-sup-placement) — the Supervisor is placed at plex
  field 0, folded by the same per-actor Σ; the forwarder takes the
  operation's own parameters and nothing else. Derivation, per the owner's
  live guidance: **Bootstrap.ck is the text** — its written
  `Actor::start::<Supervisor::Supervisor>()` sits above `Program::boot`, so
  the root is the field declared before every declared one. No implicit
  roster row, no pseudo-roster, no new surface.
  **MEASURED, and it needs a ruling: E0508's firing set is EMPTY.** Every
  position that raised it now answers something else — free `fn` + sole
  declared instance DISPATCHES (`runs: 132`), zero/undeclared/transient are
  E0505, >1 is E0504, and a `test fn` caller falls onto the pre-existing
  provider-op test-path wall (`codegen: Unsupported`, which its STATELESS
  twin already hit). The code is kept as a fail-CLOSED guard — un-seated,
  the forwarder's cell placeholder is a zero address, so deleting the check
  trades a refusal for a wild read — but it is UNREACHABLE with the
  standard stdlib: a non-empty roster always expands a shell, and a shell
  always places the root. The ruling's named trajectory ("retires when S3
  places everything") has therefore arrived early; whether it retires now or
  stands as the guard is the owner's call, surfaced rather than taken.

  -> #48 RULED (i) (watcher, same authority) — refuse the mix at check.
  A silent accept of a shape whose semantics are known-wrong is the exact
  failure mode the doors exist for, and refusal is the standing prior:
  wrong refusals cost a re-present, wrong tolerances compound. (ii) is
  refused — a tracked debt for a shape NO program uses buys nothing and
  normalizes leak-shaped semantics. Conditions: the code comes from the
  E07xx proof family, picked at the implementing slice and pinned by its
  cell in the same commit (probe becomes the cell); the diagnostic body
  names the conflicting spawn site AND the roster line, fix-line style
  (#36's precedent); "costs no existing program" is verified against the
  corpus in the landing gate, and if any program mixes after all, the
  program is fixed — admission to any ledger is CLOSED (#41). S3 inherits
  the refusal and retires or generalizes it when everything is placed. 

49. **M1: approve CONDEMNED_ALLOC_SITES +1 for ml_othello/Othello.ck (392→393)?**
    (Asked by the stack-phase orchestrator, 2026-08-15; blocks the
    slice-t0-soundness queue at its step 1 — S2 is parked green behind it.)
    The app-local `Concat<List<Disc,…>>` impl PLACES elements, so it needs
    `Alloc::os_acquire` — the only spelling that exists; M1's table is closed
    by construction and a new site is an owner decision, never a table edit.
    FOR (a): the app's `++` on a Disc board already executed os_acquire
    through the stdlib's mis-keyed Int impl — runtime behaviour unchanged,
    the SOURCE site merely moves to where it honestly belongs; the ratchet
    count states the truth instead of hiding it under the coherence hole S2
    closed. AGAINST: still +1 in a shrink-only table, and the owner's
    standing ruling (2026-08-15) is that an agent grabbing for alloc is
    presumptively wrong — so the +1 must be justified as attribution
    honesty, not as new allocation. Alternatives: (b) Board.cells becomes
    List<Int,64> — no new site, but deletes the "user element type, same one
    law" capability the app demonstrates; (c) park ml_othello entirely.
    The finished work awaits at `slice-s2-commit2-parked` (324f22d2):
    ml_othello checks clean, pure CkLang, stride 8 measured twice, pins
    re-measured (inventory 263→282: 8 re-attributed, 11 genuinely new,
    stated not excused). Ruling (a) → cherry-pick 324f22d2, land S2
    (aa74621d), branch goes green.

  -> #49 RULED: NONE OF THE THREE — the question is refused as malformed
  (watcher, at the owner's direction, 2026-08-15; the owner's words: "this
  is a prime example — give me the real answer and do not work around").
  The premises the ruling rejects: (a) grows a shrink-only table; (b)
  launders the same runtime acquisition through the already-condemned Int
  impl while erasing the capability the app demonstrates; (c) parks the app
  to buy a green gate. All three are workarounds around the same defect.
  THE REAL ANSWER: `set_cell` writes one 8-byte slot at a compiler-known
  offset inside a 512-byte board whose layout is fully determined at
  compile time — it never needed an allocation. It reaches os_acquire only
  because the bootstrap lowers every producing expression by acquiring a
  region at runtime: the compiler does not yet compute the RESULT SLOT of
  temporaries. That is the temporaries half of the slot model, and
  plan_determinism.md already names it as the register's retirement
  ("Stage 3 makes every temporary's (offset, size) compiler-computed, at
  which point Arena::alloc has no caller and Arena.ck deletes whole").
  Consequences, executed: CONDEMNED_ALLOC_SITES never grows — not for
  attribution honesty, not for anything; 324f22d2 is NOT cherry-picked
  (held as a parked reference: its stride-8 measurements and Sliceable
  views return alloc-free when placement lands; its Concat impl never
  does); S2 landed by extraction instead (dc5c4003 — the parked commit's
  superseded coherence half discarded, dbf71bd2 stands); the 3 ml_othello
  ratchet reds STAY RED — they now state the truth ("the language cannot
  yet express a placement without alloc") and are a migration state pinned
  to an active slice, never blessed; TEMPORARIES PLACEMENT MOVES TO THE
  FRONT OF THE QUEUE, ahead of slices Z/X/I/E. Standing law recorded the
  same day by the owner's own hand in CLAUDE.md ("MANDATORY RULE"): no
  shortcuts, no workarounds; memory reserved at start, no alloc at
  runtime, provable; less Rust, more CkLang — an agent reaching for a Rust
  shape or an alloc site is presumptively wrong, both directions.

50. **Does the raise cell become a named field of the program plex, readable
    from CkLang?** (Asked by the stack-phase orchestrator, 2026-08-15;
    blocks the last Stage-3 KILL — `Bootstrap.ck:63`'s unconditional
    `Meta::despawned(1, 0)`, the §1.7 reason-word lie.)
    Measured (stack 3c, d5bf6a44): the 3b boundary already records
    `ActorCrashed` + `Despawned{Crashed}` for the crashing unit itself —
    but Bootstrap.ck records reason 0 for the instances IT despawns, and
    it cannot do better: no CkLang surface names the raise cell
    (`ck_lower::raise_cell::SYMBOL` is codegen-local; the reporter fns get
    its address handed in by Rust). Every codegen-side placement probed
    regresses something: gating on FreestandingMain breaks the
    receive-less actor apps' streams; unconditional emit pulls Meta.ck
    into every freestanding binary and breaks reproducible_emit; gating on
    "the entry is Bootstrap.ck" is a per-name special case (forbidden).
    THE REAL SOLUTION (the only one under the MANDATORY RULE): the raise
    cell is a compile-time fact — a field of the program plex, placed by
    the same Σ-offset record law as every declared instance (#43's own
    words: "a declared instance's location is a NUMBER THE COMPILER
    KNOWS"; ck_lower/src/program_plex.rs already states this law). Give it
    a plex field and a CkLang name (e.g. `Meta::raise_reason()` reading
    the cell's tag word) and the kill is pure .ck:
    `Meta::despawned(1, Meta::raise_reason())` — zero Rust, Probe B's
    stream flips to reason 2, Probe A's stays 0 (Main really finished).
    Rider: this also frees CRASH_ACTOR from the 0 it was pinned to only to
    dodge this collision (compile/arena.rs:122-136). Asking: (a) yes —
    plex field + CkLang read surface, the kill lands in the same slice;
    (b) yes but the surface spelling differs (name it); (c) no — name the
    alternative that is not a workaround.

    #50 AMENDED after testing against the MANDATORY RULE (owner directive,
    2026-08-15): the phrase "a CkLang name (e.g. Meta::raise_reason())" is
    struck — it admits a Rust-wired accessor (a fn that only works because
    Rust hands it the cell's address, exactly what Meta::crash_report does
    today), which is the same workaround one level up. The rule-compliant
    ask, and now the ONLY ask: the raise cell IS a declared CkLang record —
    declared in .ck text, placed in the program plex by the same Σ-offset
    law as every roster instance, its fields read by the ordinary field
    law, no accessor magic, no address threading. Consequence: the
    hand-placed `ck_lower::raise_cell::SYMBOL` is DELETED and re-expressed
    under the record law (Rust shrinks); Meta::crash_report/crash_frame
    stop taking a handed-in `cell: usize` and read the declared record
    (their signatures lose the scaffolding parameter). Also stated: the
    cell today is an AMBIENT GLOBAL, which the actor-state invariant
    rejects — its honest home is the boundary's own record in the plex,
    which this form gives it. Options restated: (a) yes — declared record
    in the plex, kill + symbol deletion in the same slice family;
    (b) yes with a different declaration site/spelling (name it);
    (c) no — name the alternative that survives the MANDATORY RULE.

  -> #50 RULED (a), with the home named precisely (watcher, at the owner's
  direction, 2026-08-15; owner may veto). The declared-record form is the
  record law arriving for the raise boundary — #43's shape, #47's
  precedent (the Supervisor placed by the same Σ), #49's direction (a
  compile-time fact was hiding behind a runtime handle). It passes all
  three principles: reserved at start, size derived from the declaration
  (the trail capacity is #46(2)'s own number), Rust shrinks by a deleted
  SYMBOL and two deleted scaffolding parameters. PRECISION, binding: the
  cell's home is ITS UNIT'S record — a field of the actor's (or
  freestanding main's) own plex at a Σ offset, NOT one global field of
  the program record. #46(1) already measured it per-unit and named the
  per-seat future; a single shared field would re-create the ambient
  global this ruling exists to kill. Bootstrap's kill then reads the
  CRASHED instance's field: the instance's location is a compile-time
  fact (#43), the field's offset is the record law, so
  `Meta::despawned(1, <crashed>.raise.reason)` is ordinary field law at
  ordinary constants — anyone may READ a declared instance's boundary
  record for exactly the reason anyone may SEND to a declared instance
  (#47's sentence). Riders: r1 — placement follows the DECLARATION,
  never the entry file's name; the per-name gate stays forbidden, and
  reproducible_emit is the landing gate (a binary whose composition
  never reaches the record must not change by a byte). r2 — the per-seat
  trajectory stands: when parallel dispatch lands, the field moves into
  the seat plex by the same law; re-present then (#46(1) forward note).
  r3 — CRASH_ACTOR's dodge-pin (compile/arena.rs:122-136) is freed in
  the same slice family, as asked. r4 — probes become cells in the same
  commit: Probe B's stream pins reason 2, Probe A's pins 0, and
  raise.rs's false "already recorded" comment dies with Bootstrap.ck:63
  (#46(4) made that mandatory, not optional). r5 — L3 deltas reported:
  the slice must land Rust-negative (SYMBOL + two parameters out).
  (c) was examined and refused: every alternative probed in the question
  is a workaround by its own text, and the question was right to say so.
