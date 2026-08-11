# T9 — Bounded-arena stress & reconcile

| | |
|---|---|
| **Phase** | The ultimate integration test — the whole system tests itself |
| **Status** | 🚫 blocked (on R2: typed bounded runtime allocation, the "R2 wall" — [stdlib.md §9.4/§9.5](../../stdlib.md); and on [T5](T5-runtime-and-memory-inspection.md) memory inspection) |
| **Depends on** | [T5](T5-runtime-and-memory-inspection.md) (memory events off the stream) + [T7](T7-fuzz-validator.md) (the boundary/input-generation machinery — this slice is the [fifth generator](../../compiler-level-testing.md) aimed at *memory*) |
| **Co-lands with** | **R2** (typed bounded allocation / `Arena.ck` retiring `ck_rt_alloc`) — the slice that finally makes a runnable actor size to a **finite, non-zero** arena |
| **Consumes (already landed)** | the static arena-size query [`ck_types::arena_size`](../../../src/rust/crates/ck_types/src/arena_size/) (FS5.0/5.1, 77 unit tests) + `ck_driver::compile::actor_arena_size` + the runtime `ArenaHighWater`/`ArenaReclaimed` meta events (emitted by the lowered CkLang [`Supervisor.ck`/`Meta.ck`](../../../tests/corpus/stdlib/) since FS7b/FS8 — the Rust `ck_rt` emitter is deleted) + the `--mem` report (`mem_report_run.rs` (removed with the Rust actor back-end in the delete-first slice; returns with the CkLang `--mem` rebuild)) |
| **Global slice #** | assigned at landing |

The slice the whole project is ultimately built toward. Every other test asserts on *an example* — run **this** app, observe **these** events. This slice asserts on the **contract**: build an actor around its declared bounds, drive it with input engineered to saturate them, and prove the compiler's static arena reservation is a *true and tight upper bound* on what the running actor actually does.

> **Why this is the ultimate test.** It forces the language to be able to **inspect its own memory** (T5's meta-stream events are its only observation surface), it forces the runtime to be **run at max** (a saturating workload, not a happy-path example), and it forces the **entire pipeline to test itself end to end** — parse → resolve → arena-size calculation → lowering → codegen → container run → meta stream — because a single wrong byte anywhere in that chain surfaces as a soundness or tightness violation here. Nothing else exercises the full stack against a numeric contract.

## What exists today, and why it is not enough

The arena size is **computed** (static, [`arena_size`](../../../src/rust/crates/ck_types/src/arena_size/)) and **observed** (runtime, `ArenaHighWater`). Both halves are tested — but only *against themselves*:

- the 77 static unit tests prove **the formula agrees with the formula** (composition, nesting, bounds, unbounded flagging);
- `arena_reclaim_run.rs` proved a real actor allocates (`ArenaHighWater > 0`) and is reclaimed (`ArenaReclaimed`) — retired with its subject (`greeter`), parked under `tests/corpus_parked/` per `plan_actor_state.md`, owner ruling 2026-07-23; it revives with the app;
- `mem_report_run.rs` (removed with the Rust actor back-end in the delete-first slice; returns with the CkLang `--mem` rebuild) prints calculated **beside** measured — and **explicitly does not gate** `calculated ≥ measured` ([§9.4](../../stdlib.md)).

**Nothing gates the invariant that makes sizing sound rather than self-consistent: that a running actor never exceeds the arena the compiler reserved for it, and does not waste what it reserved.** That gate is currently unbuildable — the only runnable allocating corpus actor (greeter) sizes to *unbounded* (bare `String` concat → `UntypedAllocation`), and the only bounded one (helloWorld) sizes to *zero*. There is no finitely-bounded, non-zero, runnable subject. Producing one is exactly what R2 unblocks, and why this slice co-lands with it.

## Goal — three properties, each a distinct gate

Given a purpose-built bounded actor and a workload that drives its bounds:

1. **Soundness — no OOM within bounds (hard gate).** For *any* workload respecting the declared bounds, `measured ArenaHighWater ≤ calculated bounded_bytes`, always. The actor never overflows its reservation. A violation is a soundness defect: error-level, all three layers ([global quality rule 5](../../../CLAUDE.md)).

2. **Tightness — no wasted headroom (ratcheted gate).** Under a **saturating** workload — every bounded collection filled to `N`, every `rec<N>` driven to depth `N`, the `Mailbox<Msg, N>` filled to `N` — `measured` approaches `calculated`, **per region**, within alignment/padding slack. A large, persistent gap means the calculation over-provisions; in a [bounded-everything](../../../docs/impl/memory-model/README.md) language that is not free — it is arena reserved (and programs potentially rejected) for headroom never used. This is the *underflow* half: a `rec<N>` whose saturating run never observes depth `N` is a bound set too loose.

3. **Boundedness enforcement — graceful over-bound (hard gate).** For a workload that *exceeds* a declared bound, the program must **not** OOM or corrupt memory — it must fire the *designed* failure: `Panic::raise(StackOverflow)` for recursion, the OOM-by-design panic for arena exhaustion, deterministically, observed on the meta stream. This is the [locked "OOM is designed-in, not emergent"](../memory-model/README.md) principle made testable. "The stack never overflows" does not mean the depth is never exceeded — it means *exceeding it produces the designed panic, never memory unsafety*.

## The load-bearing design decision: the workload, not the assertion

The assertions above are one-liners over the stream. The hard part — and the thing that must be designed before R2 so the slice is ready the moment it unblocks — is the **workload**. A tightness check is meaningless under a non-saturating run: headroom is *expected* if the input never pushed the bound. So each subject is driven by a **paired** input set:

- an **at-max** workload → validates (1) soundness *and* (2) tightness;
- an **over-max** workload → validates (3) the designed panic, no OOM.

And the runner must **verify saturation actually happened** — observe `recursion_depth == N`, mailbox depth `== N`, collection length `== N` on the stream — otherwise a workload that quietly *failed* to saturate passes tightness for the wrong reason.

This is why the slice cannot reuse greeter or any happy-path corpus app: it needs **purpose-built subjects, one per arena factor** (the model is `state + call stack + mailbox`), each declaring a bound and each fed input that hits and then overshoots it.

## Gating fixtures

New bounded corpus apps under `tests/corpus/`, one per factor, each with an at-max and an over-max driver:

- **state** — an actor with a bounded state field (`List<Int, 8>` / a bounded record). At-max fills the state to `N`; measured peak includes and stays under the state region and approaches it. Over-max attempts an `N+1`th insert → designed OOM-by-design panic.
- **call stack + recursion** — an actor calling a `fn rec<N>`. At-max drives recursion to depth `N`; the runtime `recursion_depth` observation equals `N` and stack peak ≤ `N × frame` and approaches it (this also closes the [`rec<N>` runtime-verification gap](../runtime/R3-calls-recursion.md) — its diagnostics are pinned statically, its *sizing* is proven here). Over-max drives depth `N+1` → `Panic::raise(StackOverflow)`.
- **mailbox** — an actor receiving into a bounded `Mailbox<Msg, N>` (the [counter corpus](../../../tests/corpus_test_run/counter/) is the natural base; it already `send`s). At-max sends `N` messages; mailbox region ≤ `N × message_size` and approaches it. Over-max applies backpressure / the designed full-mailbox failure.

The shared gate promotes `--mem` from **print-only** to a **reconcile gate** for these bounded apps.

## Scope

- **In:** the three-property reconcile gate; the paired saturating/over-bound workload driver; per-region tightness comparison; saturation verification off the stream; the per-factor bounded corpus subjects; promoting `--mem` to gating for bounded apps.
- **Out:** the static sizing formula itself (landed, [`arena_size`](../../../src/rust/crates/ck_types/src/arena_size/)); grammar-driven *parser* fuzzing ([T7](T7-fuzz-validator.md)); deterministic replay of the stress run ([T8](T8-determinism-replay.md)) — a replayed saturating run diffing to zero is a natural *later* composition of T8 + T9.

## Blocked on

Three gates, all honored — [no shortcuts](README.md#built-test-runner-first--and-the-runner-already-half-exists):

1. **R2 — typed bounded runtime allocation (the "R2 wall").** Until runtime `String`/`List` construction produces a *typed, bounded* allocation, the static query returns `UntypedAllocation` (= unbounded) for anything that actually allocates, so there is no finite `N` to reconcile against. This is the primary gate; the slice co-lands with the R2 slice that produces the first finitely-bounded runnable actor. ([stdlib.md §9.5](../../stdlib.md).)
2. **T5 — memory inspection.** The three properties are all asserted off `ArenaHighWater` / `ArenaReclaimed` / the recursion-depth and mailbox-depth observations. T5 lands those as an asserted-on surface; this slice consumes it.
3. **A saturation-observable stream.** Tightness (2) needs the stream to report *that the bound was reached* — collection length, `recursion_depth`, mailbox depth at high-water. Whichever of these are not already emitted are proposed [memory-event schema](../memory-model/determinism-and-observability.md) additions co-landing with T5/M7, not unilateral additions.

## Open questions / to refine

- **The tightness slack.** It must not be an arbitrary percentage (a fixed 20 % is a ceiling, not a gate — [global quality rule 3](../../../CLAUDE.md)). The right form is **per-region and near-exact**: `calculated == measured + alignment_padding` for a region the workload provably saturates, with the tolerance **ratcheted down** as sizing precision improves. Settle the exact form when the first bounded subject exists and a real gap can be measured.
- **How saturation is proven.** Which observation confirms "the workload actually hit `N`" for each factor, and whether those observations are already on the stream or are T5/M7 schema additions.
- **Which factor gets the first subject.** Recursion is the cleanest (one number, `rec<N>`, already has static diagnostics to pair against); state and mailbox may follow as R2 makes bounded `List<T,N>` / `Mailbox<Msg,N>` construction real on the run path.
- **Interim floor before R2.** Even now, the soundness gate (1) can be held on the *fully-bounded* cases the query already produces: for every actor `is_bounded()` reports, assert `measured ≤ calculated`. helloWorld qualifies today (`0 ≤ 0`) — not vacuous: it catches a "statically allocates nothing but at runtime allocates something" regression, and it auto-extends to every bounded-non-zero actor the day R2 produces one. This floor can land *ahead* of the full slice as a ratchet seed.
