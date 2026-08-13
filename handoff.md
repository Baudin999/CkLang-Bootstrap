# handoff.md — position of record (OVERWRITE every update, never append)

Updated: 2026-08-13 · branch: wip_v2 · merging slice 2 (gate pending)

## Position
- TESTING (owner priority): slice 1 (b8095003) revived `ckc test`; slice 2
  (this merge) landed `intrinsic.call_indirect` — TESTS ACTUALLY RUN: false
  predicate fails the suite (exit != 0), true passes, soft assert lets the
  body finish. Vacuity guard deleted for a gate that can fail. Ratchet
  CONDEMNED_COMPOUNDS stayed 4 (finding: the four Test forms became
  load-bearing with dispatch; their retirement NEEDS slice 3's actor —
  justifications updated in place). SANCTIONED_OPCODES +1 (call_indirect,
  1:1, Address-sealed).
- plan_grammar: Stage 1 + 1b LANDED — Grammar.ckx is an actual grammar: 66
  productions, start symbol, keyword(42)/glyph(40) vocabularies DERIVED and
  reconciled with ck_lex both ways, red-proofed; seeding table now
  two-directional (unseeded bound fails). D7 RULED. Findings held open:
  scattered glyph dispatch IS debt #48 · and/or/not/is are parser mechanism ·
  true/false lex as keywords · LiteralDSL classes E0302-private (BROKEN
  cell). NOW IN FLIGHT: 3 adversarial reviewers (corpus / Rust-internals /
  formal lenses); the reviser follows on my verified-findings brief. End
  state: full lex/parse/check from the CkLang grammar, nothing in Rust.
- plan_sizes: S0 DONE. Next S1a/1b/1c.
- plan_determinism: DET-6 RULED; freeze ratchet live (392 sites shrink-only);
  DET-1 dormant-probe answered; register 6 LIVE; U0 not started.
- plan_phaseout QUEUED (c244573f): Rust -> mechanism only; gated on register
  zero, capabilities complete+tested, grammar pipeline complete.

## The test-fn chain (owner-ordered; slice 3 RESEQUENCED 3a-3d after four
## probed blockers — a test body cannot send/start an actor, the test entry
## drives no tick drain, OpDispatch binds FnId not a provider instance +
## rows aren't name-resolved, and verdict readback needs request/reply)
- 3a MERGED (a8863a98): effect Assert IS CkLang source; rows DENOTE (E0506,
  one generic walk over all row positions); builtin registration deleted (an
  empty closure has zero effects); ops at the driver seam (Panic precedent —
  the tier materializes predicate source text). By-name recognizers'
  soundness re-grounded on N2/E0501.
- 3c-i MERGED (ffaad5dd): actor X provides E parses/binds/dispatches
  (stateless helpers are ops; clause rides the desugar side-table). Probed:
  actor-provided op runs 42. todo_effect 2 traps -> 0 as predicted.
  Boundary found: a STATEFUL helper becomes an Ops trait method (not a
  module item) — unregistrable AND uninstantiable; the unsupplied-op
  diagnostic was deliberately NOT landed (it would lie). Check/run
  divergence = provider DI runs on emit only; NEXT COMMIT (in flight, same
  agent): move provider DI to check — makes the diagnostic and the
  inexpressible cell honest. Then 3c-ii (actor substrate on test path), 3d.
- FLAKE SOLVED — IT IS HARDWARE (merged): i9-14900KS Vmin Shift
  Instability; physical core 16 (logical CPUs 8/9) mis-executes control
  transfers — 79/79 impossible-IP faults on that core over 4 days
  (p ~ 1e-59). The "container contention" class was the same defect:
  unwrap_or(-1) rendered signal-killed children as exit numbers, and both
  harnesses invited BLESSING the crash — fixed (common::exit_code panics
  naming the signal). CORE OFFLINED by owner (2026-08-13,
  verified: online = 0-7,10-31) — gates are trustworthy again this boot.
  NOT boot-persistent: after any reboot, verify /sys/devices/system/cpu/
  online shows 0-7,10-31 before trusting a gate (systemd unit offered,
  owner installs). Still pending: RMA (Intel 5-yr extended warranty),
  BIOS Intel Defaults check.
- plan_call_stack.md MERGED for owner review (611 L, nine [PROPOSED]
  decisions). Probed IST: an untrapped raise reports ONE line, no frames,
  no span (span words loaded then discarded); an actor crash logs as a
  NORMAL despawn in the meta stream; corpus pins say call stack 0 B while
  the spawn chain needs 409 B; check/run/query are a three-door asymmetry.
  Design hinge: raise is an error-return transform, so the trail writes on
  the propagation check's TAKEN branch — zero happy-path cost, no new
  floor leaf. Stages 0-6; E0760+ proposed for the proof family (E0701-55
  taken); guard returns as a synchronous narrow.
- 3b: provider-INSTANCE DI along the declared row (OpDispatch grows past
  OpId->FnId) — this retires the ambient cell.
- 3c: actor substrate on the test path (Supervisor root, registry, drain;
  start/send legal from the entry).
- 3d: the Assert actor lands; ratchet 4 -> 0; verdict flow to actor state.
- OWNER (new): assert vocabulary drift — registered check/equal/guard,
  implemented check/equal only, slice-5 sketch says Assert::true (exists
  nowhere); and guard's fatal-shape re-ruling (docs/meta-stream.md).
- SLICE 4: `effect AST` — test fns parse source and inspect the tree as
  CkLang values (§2d capture records ARE the node types); Rust parser tests
  begin retiring.
- SLICE 5 (owner, 2026-08-13): `effect Runtime` — verify size: e.g.
  Assert::true(sizeof<Person>() == Runtime::getsize(p), "...") and
  Runtime::getfnsize(foo) == 32B. Compile-time claim vs measured runtime
  allocation, asserted in test fns — memory proofs become executable
  capabilities (phaseout precondition).

## In flight
- test-fn 3a agent: effect Assert into Assert.ck + row name resolution.
- 3 grammar adversarial reviewers (report-only, no commits).
- QUEUED SLICE (PROMOTED — next merge window): gate-flake investigation.
  THREE observations now: capability-binary SIGSEGV in the 1b agent's run,
  a SECOND SIGSEGV with distinct signature in the 3a agent's run 2, and
  repeated first-run-after-rebuild gate 101s at merges (all green on
  re-run). A flaky gate is a quality defect and it is getting worse.

## Open owner decisions (blocking marked ▲)
- ▲ NEW: the effect-graph law. E0413 (under/over-declared rows) needs
  docs/effect-rows.md WRITTEN — docs/effects.md cites it 3 times with line
  numbers and the file does not exist. Measured debt an eventual ruling
  accepts: 268 under-declared fn/effect pairs (224 Assert in corpus test
  fns · 39 Panic — the FLOOR itself: 25 raise sites, zero effect Panic
  rows in the whole stdlib · 3 Log · 2 TaskStore). Retires half of the
  BROKEN effect_row_is_not_checked_yet when ruled and landed.
- grammar: P3/P4/P5 · D6 TypeRef RULED YES (owner 2026-08-13 — S4 and the
  sizes structural Σ ungated; marker flip rides the reviser's commit) · sizes: trait Sized · units ·
  derived tag · ClifRepr · determinism: DET-2 door · DET-3 bound · E-codes ·
  DET-7 · sanctioned memory pattern for cells (slice 3's actor-state answers
  the Assert case) · docs findings (coherence key, B7, two-file carve-out,
  plan_units) · .worktrees/ parked checkouts keep-or-discard · slice 1's
  fifth `tests:` verdict (merged; veto window open)
- capture-record footprint RULED (owner 2026-08-13): SPANS — captured
  nodes are spans/indices into source (the CST's span-keyed model), never
  inline recursive records; capture-record size is a small constant per
  production. Reviser records it and designs §2d rows against it.
- phaseout (when active): FFI shape · Lower.ck claims-vs-table · LOC ratchet

## Gates
- Full gate green (exit 0) on the 1b merge tree. CELL_COUNT 324 · BROKEN 39 · UNMARKED 149. Known flake class:
  container contention (sizes_pin primes; one capability first-run).
