# Determinism & observability

The two payoffs that are **uniquely CkLang's** — they exist because of ambitions
no other language has at its core: deterministic record/replay
([R12](../runtime/R12-deterministic-replay.md), the rr/Pernosco lineage in
[principles.md](../../principles.md)) and the [meta substrate](../../meta-substrate.md)
as a first-class control channel. A conventional allocator ignores both; CkLang's
should be built for them.

> **Status: proposed.** Both feed the ownership-model and replay design passes,
> and observability needs new variants in the closed `MetaEvent` sum type
> ([meta-substrate.md](../../meta-substrate.md#the-closed-metaevent-sum-type)).
> Implemented in [M7](M7-determinism-observability.md), co-landing with
> [R12](../runtime/R12-deterministic-replay.md).

## Deterministic allocation

Raw machine pointers are a determinism hazard: their values vary run to run
(ASLR, allocator state, scheduling), so a heap full of pointers can never be
compared or replayed bit-for-bit. Deterministic replay then has to work *around*
the heap (rr does it at the syscall layer). CkLang can instead make the heap
itself deterministic:

- **Arena-relative handles, not pointers.** An intra-arena reference is an
  **offset into its arena**, not an absolute address. A `(arena-id, offset)`
  handle is identical across runs, which makes an arena:
  - **relocatable** — it can be moved or remapped without rewriting interior
    references (also useful for growth, [arenas.md](arenas.md));
  - **snapshot-able** — a `memcpy` of the arena block *is* a valid snapshot, with
    no pointer fix-up;
  - **replay-stable** — two runs that allocate in the same order produce
    byte-identical arenas, so [R12](../runtime/R12-deterministic-replay.md)'s
    "replays to an identical state" check becomes a literal memory compare.
- **Deterministic bump order.** Within an actor, allocation order follows
  execution order, which replay already reproduces. The only nondeterminism is
  cross-actor interleaving, which R12 records and replays at the scheduler.

This is a genuine differentiator: "the heap is content-addressable and
replayable" is a property you design *in* at the allocator, not bolt on later.

## Allocation observability

Because the runtime already emits a [meta stream](../../meta-substrate.md), the
allocator can make memory behavior **observed rather than hunted**. Proposed
events (new variants on the [`MetaEvent` sum type](../../meta-substrate.md#the-closed-metaevent-sum-type),
subject to that doc's emission discipline and
[mode-based emission](../../meta-substrate.md#mode-based-emission)):

- **`ArenaHighWater`** — an actor's peak arena size, per message and lifetime.
- **`MessageAllocated`** — bytes allocated handling one message (scratch churn).
- **`BufferFrozen`** — a `freeze` happened: size and which arena adopted it.
- **`ArenaReclaimed`** — a scratch reset or an actor-death whole-arena free.

What this turns invisible bugs into visible signals:

- A **leak** is no longer silent. It is "this actor's `ArenaHighWater` grows every
  message" or "this arena was never `ArenaReclaimed`" — a pattern the AI's
  verify-and-adapt loop ([principles.md · the context triangle](../../principles.md#the-context-triangle-header-test-meta))
  reads directly off the stream.
- **Allocation churn** (an accidental O(n²) build that should have used a buffer)
  shows up as `MessageAllocated` climbing with input size — the meta stream
  *teaches* the buffer idiom by making its absence measurable.

No other language can do this, because no other language has the meta substrate as
a first-class, always-present control channel rather than an opt-in profiler. It
is the memory-model expression of the language's maintenance thesis: the AI
maintains what it can observe.

## Open questions

- **Handle representation.** `(arena-id, offset)` width. Handles are
  **intra-arena only** — a `send` serializes a value and the receiver deserializes
  its own copy ([capabilities.md](capabilities.md)), so there are no cross-actor
  *references* to represent; the only thing that crosses as a "reference" is a
  `tag` / `ActorId`, which is an identity, not an arena handle.
- **Overhead and sampling.** Per-allocation events are too much; the likely shape
  is per-message aggregates (`MessageAllocated`, `ArenaHighWater`) plus
  significant point events (`BufferFrozen`, `ArenaReclaimed`), gated by
  [mode-based emission](../../meta-substrate.md#mode-based-emission).
- **Determinism under multi-carrier.** The as-if optimizer + multi-carrier
  scheduling ([R10](../runtime/R10-as-if-optimizer.md)) must not perturb the
  arena order replay depends on; the allocator and R10 co-design here.
- **Extending `MetaEvent`.** The events above must be added to the closed sum type
  in [meta-substrate.md](../../meta-substrate.md#the-closed-metaevent-sum-type) —
  a design change there, not a unilateral addition here.

## How this connects

- **[arenas.md](arenas.md)** — handles index into arenas; reclaim events fire on
  scratch reset and actor death.
- **[../runtime/R12-deterministic-replay.md](../runtime/R12-deterministic-replay.md)** —
  the consumer of replay-stable arenas.
- **[../../meta-substrate.md](../../meta-substrate.md)** — where the allocation
  events live and how emission is gated.

## Slices

[M7 — Determinism & observability](M7-determinism-observability.md).
