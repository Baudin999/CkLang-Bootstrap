# Memory model implementation

The `docs/impl/memory-model/*` docs describe the **substrate every CkLang
program stands on**: how memory is laid out (**static frame layout** inside
per-actor arenas, no GC and no surface allocator), what may be mutated / shared /
sent (reference capabilities), how immutable values are built (buffers) and
viewed without copying (spans), and how all of that stays deterministic and
observable (replay-stable handles + allocation telemetry on the
[meta substrate](../../meta-substrate.md)).

The one definition everything else hangs on: **an arena is the hard boundary
around one actor's static frame layouts** — the wall nothing inside can reach
past, and the unit against which out-of-memory is measured. It is not a heap and
not, primarily, a bump allocator; see [arenas.md](arenas.md).

This directory is intended to be **the root of the actual memory-subsystem
implementation** — the runtime floor ([runtime/](../runtime/README.md)) allocates
*through* it, the type checker enforces its capability rules, and the stdlib
collection/string types ([type_collections.md](../../stdlib/type_collections.md),
[type_strings.md](../../stdlib/type_strings.md),
[type_buffer.md](../../stdlib/type_buffer.md)) are the values it produces.

## Read this first: what is committed vs. proposed

Per the implementation rule ([../README.md](../README.md) · "an impl doc may not
commit to a language-design question that hasn't been resolved in `../`"), this
directory is a **scaffold**. It captures two very different kinds of content, and
keeps them visibly separate:

| | |
|---|---|
| **Committed** (locked in the language design) | No GC ([principles.md · No GC](../../principles.md#no-gc)); **static frame layout** — every binding is a fixed `(offset, size)` slot, the compiler does alloc/free, no surface allocator (locked 2026-06-30, [arenas.md](arenas.md)); **arena = hard boundary** around one actor's frame layouts; **three nested bounded regions** (call stack / call-slots / actor instances) so total system RAM is computable before run; the **bounded mailbox** (`Mailbox<Msg, N>`) and the rejection of backpressure-as-buffering; per-actor arenas + ownership-transfer-on-`send`; the **build-then-freeze** primitive and its move semantics ([stdlib/type_buffer.md](../../stdlib/type_buffer.md), locked). |
| **Proposed here** (research-backed, *feeds* a design pass, does **not** yet bind the language) | The **reference-capability lattice** ([capabilities.md](capabilities.md)); **spans** as stack-only views ([buffers-and-spans.md](buffers-and-spans.md)); **deterministic arena offsets** and **allocation observability** ([determinism-and-observability.md](determinism-and-observability.md)). Still open in spelling, not principle: the **call-slot overflow policy** (scale-out vs crash-and-supervise) and **what a full-mailbox `send` does** ([arenas.md](arenas.md)). |

The proposed items are written here because the design conversation that produced
them happened against concrete implementation needs (the `route/` corpus parser
exposed the string/list build gap; see [stdlib/type_buffer.md](../../stdlib/type_buffer.md)).
They are the **input to the ownership-model design pass** — the still-open work
that overlaps [todo #6 (actor-bounded resources / linear types)](../../../todo.md)
and [todo #9 (runtime architecture)](../../../todo.md). When a proposal locks, it
graduates into a `../`-level design doc (e.g. a future `docs/memory.md` or a
section of [principles.md](../../principles.md)), and the slice that implements it
flips 🚫 → ⬜ here. **No slice below lands ahead of the design it needs.**

## Design pillars

Four docs, each a pillar of the model:

1. **[arenas.md](arenas.md)** — layout. The arena as a hard boundary around one
   actor's **static frame layouts**; sizes computed by the compiler; the three
   nested bounded regions (call stack / call-slots / actor instances); stack
   discipline (return is the free) instead of a scratch reset; the bounded
   mailbox and the unified three-boundary overflow model. No GC, no surface
   allocator, no borrow checker.
2. **[capabilities.md](capabilities.md)** — ownership. A small reference-capability
   lattice (mutable-unique / immutable-shared / opaque-identity) that makes
   `freeze`-consumes and the `send` ownership-transfer fall out of one model, and gives
   data-race freedom in the actor model with no locks. The principled home for
   the move/borrow checker the buffer spec defers.
3. **[buffers-and-spans.md](buffers-and-spans.md)** — building and viewing.
   Buffers (the locked `Buffer<T>` / `StringBuf`) as the *only* incremental-build
   path; spans as zero-copy, stack-only views for allocation-free parsing/slicing.
4. **[determinism-and-observability.md](determinism-and-observability.md)** — the
   two CkLang-unique payoffs. Arena-relative handles for bit-identical replay
   ([R12](../runtime/R12-deterministic-replay.md)); allocation telemetry emitted to
   the meta substrate so leaks/churn are *observed*, not hunted.

## The slice cascade

Slices are local to this subsystem (`M1…M7`). Global slice numbers (the
[slices.md](../slices.md) index) attach **at landing**. The memory subsystem is
cross-cutting — its pieces co-land with the runtime floor and the type checker
rather than as one isolated stage — so each slice names the runtime / front-end
slice it travels with.

| # | Slice | What it lands | Co-lands with | Status |
|---|---|---|---|---|
| [**M1**](M1-arena-substrate.md) | Arena substrate | the arena boundary + static frame layout; one arena per actor; whole-arena discard on actor death; the `ActorTerminated` arena-free meta event | runtime [R8](../runtime/R8-the-floor.md) (the floor's layout + free) | ⬜ |
| [**M2**](M2-scratch-arena.md) | State / stack split | the state-region vs. call-stack split (return frees the frame, not a per-message reset); the call-slot free-list of fixed-shape frames | [R8](../runtime/R8-the-floor.md) / [R9](../runtime/R9-lifetimes-supervision.md) | 🚫 |
| [**M3**](M3-buffers.md) | Buffers | `Buffer<T>` / `StringBuf` backed by the arena; `freeze` adopts the buffer's storage in place | front-end (buffer types) + M1 | ⬜ |
| [**M4**](M4-ownership-checker.md) | Ownership / capability checker | the capability lattice enforced statically: `freeze` consumes, `send` moves, use-after-move is a compile error | type-system stage; **the ownership-model design pass** | 🚫 |
| [**M5**](M5-spans.md) | Spans | stack-only zero-copy views (`Span<T>` / `StrSpan`); escape is a compile error; allocation-free slicing/parsing | type-system stage; span design decision | 🚫 |
| [**M6**](M6-oom-upcall.md) | OOM upcall | arena page-map failure raises a first-class `Panic::raise(OutOfMemory)` instead of aborting | runtime [R11](../runtime/R11-oom-panic-upcall.md) | ⬜ |
| [**M7**](M7-determinism-observability.md) | Determinism & observability | arena-relative handles for replay-stable heaps; allocation telemetry on the meta stream | runtime [R12](../runtime/R12-deterministic-replay.md); meta emission table | 🚫 |

## The ordering is forced

Like the runtime cascade, this sequence is a dependency chain:

- **M1 is the floor's layout substrate.** Nothing in the model exists until there
  is an arena boundary and a computed frame layout inside it. It cannot land
  before the runtime reaches its floor ([R8](../runtime/R8-the-floor.md)) — and
  [runtime.md](../../runtime.md#the-native-floor) is explicit that the floor's
  layout machinery and its `send` transport are one big-bang, not separately
  sliceable. So M1's machinery lands *inside* R8; this doc is the substrate view
  of that work.
- **M3 (buffers) needs M1** — a buffer's `freeze` is the moment frame-layout
  storage becomes an immutable value; before the arena, `Buffer`/`StringBuf` fall
  back to the host allocator (usable in the pure-executor era, [R1–R7](../runtime/README.md)).
- **M4 (capabilities) and M5 (spans) are front-end / type-system work**, gated on
  the ownership-model design pass, not on the runtime. They are what make `freeze`
  and `send` *checked* rather than merely *intended*.
- **M6 (OOM) and M7 (determinism/observability) are upcalls** — they need a floor
  to upcall from and a scheduler to record; they travel with
  [R11](../runtime/R11-oom-panic-upcall.md) and [R12](../runtime/R12-deterministic-replay.md).

## Status legend

Same as [../slices.md](../slices.md): ✅ landed · ⏳ in progress · ⬜ not started,
design locked · 🚫 blocked on an open design item.

## How this integrates with `slices.md`

This directory is the detail doc for the **memory subsystem**, the role
[03-parser.md](../03-parser.md) plays for the parser and
[runtime/](../runtime/README.md) plays for the executor. The `M1…M7` labels are
this doc's internal sequence; they are **not** global slice numbers. When a slice
lands: assign its global number in [slices.md](../slices.md), move its row to
**Done** there, and point the row at the most specific anchor here. Several M-slices
will land *in the same PR* as the runtime floor slice they travel with — note the
shared global number on both rows.

## See also

- [../../principles.md#no-gc](../../principles.md#no-gc) — the committed no-GC stance this model implements.
- [../runtime/README.md](../runtime/README.md) — the executor that allocates through this substrate; the floor (R8), OOM upcall (R11), replay (R12).
- [../../stdlib/type_buffer.md](../../stdlib/type_buffer.md) — the locked buffer contract M3 implements.
- [../../runtime.md#the-native-floor](../../runtime.md#the-native-floor) — what lives below the floor; the arena + `send` transport big-bang.
- [../../types.md#actor-bounded-resources](../../types.md#actor-bounded-resources) — resource lifetime is the owning actor's lifetime, the design rule arenas cash out.
