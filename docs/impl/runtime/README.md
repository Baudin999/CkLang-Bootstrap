# Runtime implementation

The `docs/impl/runtime/*` docs describe the **executor** — the engine that turns a type-checked program into behavior and into a [`MetaStream`](../../meta-substrate.md). The contract it implements is [`../../runtime.md`](../../runtime.md) (one actor semantics, plural lowerings, the native floor); this directory is the mechanics, built one slice at a time per [../slices.md](../slices.md).

It is built **test-runner-first**. The first slice that lands is not "a scheduler" or "an allocator" — it is the smallest engine that can *execute one `test fn` and emit a `MetaStream` the test harness can assert on*. Every subsequent slice widens what that runner can execute. The organizing goal is to reach an executing test in the fewest slices and to grow a real test corpus from the first slice onward.

## Why test-runner-first

[compiler-level-testing.md](../../compiler-level-testing.md) already specifies the harness, `trap`, the four validators, and the failure-report surface, and the `.cktest` harness has shipped since slice 1 — it injects `Tokens`, `Cst`, `Ast` by parameter type. Two injectable artifacts in its DI surface are marked *post-interpret* and do not yet exist: `MetaStream` and `RuntimeState`. **The runtime is the missing engine that makes those two artifacts real.** Nothing else in the test framework is waiting on new design.

Three consequences make this the right starting point, not merely a convenient one:

1. **Fastest path to a corpus.** The moment one pure `test fn` executes and the harness can assert on its `MetaStream`, the [context triangle](../../principles.md#the-context-triangle-header-test-meta) (header + test + meta) is closed and tests accumulate. Every later slice is then exercised by the corpus the earlier slices made writable — the suite grows ahead of the engine, not behind it.
2. **The runner is the as-if contract's only verifier.** The as-if rule ([todo #9.1](../../../todo.md)) is defined *observationally*: a lowering is legal iff the four observable properties are preserved (see [runtime.md](../../runtime.md#one-semantics-plural-lowerings)). `MetaStream` is that observation apparatus. Without the runner there is no way to *check* a lowering, so the runner necessarily precedes the optimizer the open contract governs.
3. **The cascade is already written as trap examples.** Each slice's gate is a fixture that already appears in [compiler-level-testing.md](../../compiler-level-testing.md): `trap<AssertViolation>`, the `ActorSpawn` meta event, `trap<Exception::OutOfMemory>`. A slice is done when its example trap fires.

## The ordering is forced

The slices land in sequence, and the sequence is a dependency chain, not a preference. One rule governs it:

> **The executor only ever evaluates what the front-end can already produce typed HIR for.**

The interpreter runs on type-checked HIR (see [../README.md](../README.md) pipeline). It may not evaluate a construct the type checker cannot yet type — that would run ahead of soundness. So each runtime slice carries a **front-end prerequisite**, and name-resolution + type-checking widen in lockstep, never behind. This is "thin vertical, then thicken": rather than completing name-res and type-check fully before the runtime starts, each front-end stage admits exactly the constructs the next runtime slice needs — and no more.

The chain is internal to the runtime too: mocked effects (Phase B) need the dispatch machinery; real effects (C) need the crossing intrinsic; concurrency (D) needs the floor that nothing before it required; the upcall features (E) need a floor to upcall *from*. None can be reordered.

## Status legend

Same as [../slices.md](../slices.md): ✅ landed · ⏳ in progress · ⬜ not started, design locked · 🚫 blocked on an open design item.

## The slice cascade

Slices are local to this stage (`R1…R12`). Global slice numbers (the `slices.md` index) attach **at landing**, continuing from wherever the front-end stages leave off — the runtime cannot land before name-resolution and type-check produce HIR, so its global numbers are not yet assignable.

| # | Slice | What it lands | Gating fixture — the trap that fires | Status |
|---|---|---|---|---|
| [**R1**](R1-executor-core.md) | Executor core | tree-walk eval of literals, arithmetic / comparison / logical ops, and ambient `Assert::*` (soft ops + `guard`); minimal `MetaStream` (test lifecycle + `AssertEvaluated` events); `trap` reconciliation wired to the harness | a failing `Assert::guard` fires `trap<AssertViolation>`; a passing one yields a clean stream | ⬜ |
| [**R2**](R2-bindings-control-flow.md) | Bindings & control flow | `let`, blocks, `if`/`else`, `match`, `while`, `for`, ranges | a `match`/`for` test computes the expected value | ⬜ |
| [**R3**](R3-calls-recursion.md) | Calls & recursion | function application, call frames, recursion, lambdas (the `(e: MetaEvent) => …` predicates the harness's `Assert::*` combinators use) | a recursive helper + a lambda predicate evaluate | ⬜ |
| [**R4**](R4-unhappy-path.md) | Unhappy path | typed error values, `return`, `catch`, `defer`, error propagation | `trap<UserError>` fires; `defer` runs on the error path | ⬜ |
| [**R5**](R5-exception-path.md) | Exception path | `panic`, `Exception` payloads, stack unwinding with `defer` (OOM excluded — needs the allocator, see R11) | `trap<Exception::*>` fires for a deliberate `panic` | ⬜ |
| [**R6**](R6-mocked-effects.md) | Mocked effects | effect dispatch + provider auto-DI; `test { }` mock blocks wired as **synchronous-local** providers (`state` / `fn` / `seed fn`). No floor, no FFI | a test with a mocked effect asserts on the mock; effect-call meta events emit | ⬜ |
| [**R7**](R7-native-leaf.md) | Native leaf | the crossing intrinsic + native-leaf lowering; first real provider (`Time::now` → `clock_gettime`) | a test against the real `Time` provider; meta event identical in shape to its mock | ⬜ |
| [**R8**](R8-the-floor.md) | The floor | minimal floor — single carrier, one mailbox impl, round-robin scheduler, arena alloc + ownership-on-`send` transport; one actor's `spawn` / `send` / `receive` | `meta_emits_actor_spawn` (`ActorSpawn`) + `MessageSent` / `MessageReceived`; `trap`'s any-order rule first earns its keep | 🚫 |
| [**R9**](R9-lifetimes-supervision.md) | Lifetimes & supervision | `Ephemeral` / `Singleton` / `Bound`, supervisor restart, `despawn` | a supervised child dies and restarts; the meta stream shows the restart | 🚫 |
| [**R10**](R10-as-if-optimizer.md) | As-if optimizer + multi-carrier | the formal as-if contract: reclassify naively-concurrent actors to native-leaf / synchronous-local where provable; multi-carrier / work-stealing | the same Phase-A–D fixtures pass with a **meta-stream diff of zero** against their unoptimized run | 🚫 |
| [**R11**](R11-oom-panic-upcall.md) | OOM → panic upcall | the allocator upcalls a first-class panic on page-map failure instead of aborting | `trap<Exception::OutOfMemory>` fires under a constrained arena | ⬜ |
| [**R12**](R12-deterministic-replay.md) | Deterministic replay | scheduler records its ordering decisions via upcall; replay seed; divergence reports | a recorded concurrent test replays to an identical meta stream | 🚫 |

Each row's `#` links to that slice's own **refinable spec file** (`R1-*.md` … `R12-*.md`): its goal, gating fixture, front-end prerequisite, dependency, and open questions, grown before and as the slice lands. This table stays the index; the per-slice files are where a slice is refined, and the [phase detail](#phase-detail) below is the cross-slice narrative. The two doc axes are distinct: the `Rn-*.md` files are the per-slice **spec / refinement** surface, while the [per-phase docs](#planned-per-phase-docs) (`00-executor.md` …) are the **landed-mechanics** references, each grouping the slices of one phase and written only once that phase's first slice lands.

Hot-reload (impl doc 09) is a later phase of this same cascade and is numbered after R12; it is not yet sliced.

## Phase detail

### Phase A — the executor (R1–R5): get tests running

This is the priority. R1 is deliberately the smallest executable vertical: enough evaluation to run `Assert::check(1 + 1 == 2, "arithmetic holds")`, enough `MetaStream` to record that it ran, and the `trap` reconciliation that turns "it ran" into "it passed / failed." From R1 on, the corpus can grow.

R2–R5 widen the runner to cover any *pure* CkLang program and **every failure category except OOM**: R4 lands the unhappy (typed-error) path, R5 the exception (panic) path, and R1 already covers the assert observation (soft asserts + `guard`). The happy path is the default. This front-loads the [failure-and-observation model](../../principles.md#failure-modes-and-the-observation-axis) into the engine before any floor exists, which is exactly what makes the early corpus trustworthy: a test can assert against every failure path the language has.

**Front-end prerequisite:** R1 needs name-res + type-check for primitives and operators only; R2 adds binding/pattern resolution and control-flow result types; R3 adds function signatures and application; R4 touches the error-row typing (and brushes [effect graph](../../effects.md)); R5 needs the `Exception` types. Each is a thin widening, landed in step with its runtime slice.

Phase A is gated **only on the front-end** — none of items 1, 3, 7, or 9.1 touch it. It is the work that can start as soon as name-resolution and type-check produce HIR for the relevant subset.

### Phase B — mocked effects (R6): hermetic effectful tests

R6 lands the effect-dispatch + auto-DI mechanism and wires `test { }` mock blocks as synchronous-local providers. Effects stay pure CkLang — no floor, no foreign code — so the corpus can now cover effectful logic hermetically. The *mechanism* is design-locked (DI per [effects.md](../../effects.md); mock blocks parsed in slice 27). Fixtures for the **standard** effects (`Log`, `Net`, `Time`, …) wait on their contracts ([todo #7](../../../todo.md)); user-defined effects need nothing further.

### Phase C — native leaf (R7): first real I/O

R7 introduces the single irreducible foreign capability the cheapest lowering needs — the crossing intrinsic — and the native-leaf lowering on top of it ([runtime.md](../../runtime.md#the-actor-lowering-taxonomy)). `Time::now` is the natural first provider: stateless, synchronous, one foreign call. The gate is that its real meta event is shape-identical to its R6 mock — proof the observation surface is constant across the lowering, per the contract.

### Phase D — the floor (R8–R10): concurrency

R8 is **the big bang**: the smallest concurrent program drags in scheduler, mailbox, transport, and arena-on-`send` together — they are mutually recursive and cannot be sliced finer (see [runtime.md](../../runtime.md#the-native-floor)). Keep it minimal: single carrier, one mailbox, round-robin, no work-stealing. R8's *machinery* is design-locked (floor in `runtime.md`, `Mailbox` transport in [actors.md](../../actors.md#inter-actor-transport)); its **`spawn` surface** — what `Type::spawn()` returns to the caller — is open ([todo #1](../../../todo.md)), so the slice is blocked there, not on the engine.

R9 adds lifetimes and supervision (the rest of [todo #1](../../../todo.md)). R10 lands the formal **as-if contract** ([todo #9.1](../../../todo.md)) as an *optimizer* over the naive `spawn ⇒ concurrent, else synchronous-local` classifier R8 ships with — and its acceptance test is the strongest the harness offers: the whole prior corpus re-runs under optimization with a zero-diff meta stream.

### Phase E — upcalls (R11–R12): failure-mode and replay

R11 makes OOM a first-class panic via the allocator upcall ([runtime.md](../../runtime.md#the-floors-two-interfaces)) — the one failure mode Phase A deferred. R12 lands deterministic replay: the scheduler records ordering through an upcall, and a recorded concurrent test replays to an identical stream. R12 co-designs with the replay doc (impl doc 10) and the standard-effect recording surface ([todo #7](../../../todo.md)).

## Planned per-phase docs

Each is written when its first slice lands (per [../README.md](../README.md): impl docs grow with slices, and may not commit to an unresolved design question):

| Doc | Covers | First slice |
|---|---|---|
| `00-executor.md` | eval, failure-and-observation reporting, `trap` reconciliation, `MetaStream` emission | R1 |
| `01-mock-providers.md` | effect dispatch, auto-DI, synchronous-local mocks | R6 |
| `02-native-leaf.md` | the crossing intrinsic, native-leaf lowering | R7 |
| `03-the-floor.md` | scheduler, mailbox, transport, carrier, arena | R8 |
| `04-upcalls.md` | OOM→panic, replay recording, supervision, meta seeding | R11 |

## How this integrates with `slices.md`

This directory is the detail doc for the **interpreter / runtime** stage of [../slices.md](../slices.md) — the role `03-parser.md` plays for the parser. When a runtime slice lands: assign it its global number in `slices.md`, move its row to **Done** there, and point the row at the most specific anchor here. The `R1…R12` labels are this doc's internal sequence; they are not global slice numbers.
