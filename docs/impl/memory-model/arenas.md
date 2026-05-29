# Arenas & regions

How memory is allocated. CkLang has **no garbage collector**
([principles.md · No GC](../../principles.md#no-gc)); allocation is **arena
(region) based**, and the arena's lifetime — not a tracing collector — is what
reclaims memory.

## The committed core

Two decisions are locked in the language design:

- **One arena per actor.** Everything an actor allocates comes from its own
  arena. Actors share no mutable memory, so no arena is touched by two actors at
  once — the data-race-free actor model ([capabilities.md](capabilities.md)) and
  the per-actor arena reinforce each other.
- **Whole-arena reclaim on actor death.** When an actor terminates, its arena is
  dropped in one operation — no per-object frees, no tracing, no finalizer walk.
  This is the no-GC story: lifetime is *structural* (tied to the owning actor),
  per [types.md · Actor-bounded resources](../../types.md#actor-bounded-resources).

The lineage is **Erlang's per-process heaps**: each BEAM process has its own heap,
collected independently, and a dying process frees its heap wholesale. CkLang
keeps the per-actor isolation and the cheap-death property, and replaces
per-process GC with arena reclaim — no collector at all.

## No heap — the dual of no cross-actor sharing

A garbage-collected heap is only forced when a value's lifetime is bounded by no
structural scope and no single owner can decide when to free it — which is what
shared, indeterminate-lifetime data creates. Here every value lives in an arena
(scratch = one message, state = the actor's life) and crosses actor boundaries
only as a *copy* (`send` is serialize → deserialize, [capabilities.md](capabilities.md)),
so every lifetime is structural and reclaim is always wholesale: no per-object
free, no tracing, no refcount, no heap. The dual is worth stating outright —
implementing genuine zero-copy cross-actor *sharing* is exactly what would drag a
refcount or a shared-immutable region back in, so staying copy-on-send is what
keeps the heap gone. (The arena's own pages still come from the OS wholesale, and
very large objects may be tracked individually — see
[below](#large-objects-and-growth) — but neither is a managed/GC heap.)

## Arena size is inferred from the actor's types

**Locked 2026-05-28.** An actor's arena size is **computed by the compiler** from the actor's reachable types — not configured, not estimated, not user-annotated as a number. The mechanism is the [bounded-collection rule](../../types.md#collections-carry-a-maximum-size): every collection type carries its maximum size at the type level (`List<Int, 12>`, `String<256>`, `Buffer<u8, 4096>`), bounds compose recursively (a record's bound is the sum of its fields'; a variant's is the max of its variants'), and the actor's arena bound is the sum of every live value's max size plus the scheduler / mailbox / defer overhead. Compiler-computable, statically.

The consequence: **out-of-memory becomes a designed-in failure mode, not an emergent one.** Either the bounds compose to fit the actor's declared arena and the actor cannot OOM by construction, or the compiler rejects the actor declaration with the offending field cited. The runtime [`Panic::raise(OutOfMemory)`](../runtime/R11-oom-panic-upcall.md) fires only when an explicit overflow happens (a `Buffer<T, N>` filled past `N`, etc.) — never because a hidden allocation failed somewhere.

Two adjacent bounds still need a home in the type / actor declaration to make the sum complete:

- **Stack-depth bound** per actor — bounds the call stack inside one behavior. Probably `actor X { stack: 256 }` or equivalent, with `Panic::raise(StackOverflow)` (an ordinary `data composes Error`) on exceed.
- **Mailbox-depth bound** per actor — bounds how many messages can sit queued before send back-pressures. Probably `actor X { mailbox: 8 }`. Locked-in shape pending [actors.md](../../actors.md).

These are uniform with the collection bound: written by the user, enforced by the compiler, exceed fires a catastrophic raise.

## Bump-pointer allocation

Within an arena, allocation is a **bump pointer**: keep a cursor, hand out the
next *n* bytes, advance the cursor. Allocation is O(1) and branch-light;
"freeing" the whole arena is resetting the cursor. The wins are the classic
region wins:

- **Speed.** Allocation is a pointer add; bulk free is a pointer reset.
- **Locality.** Objects allocated together sit together — cache-friendly, the
  data-oriented-design payoff.
- **No fragmentation within a lifetime.** A region fills linearly; there are no
  free-list holes to manage.
- **Whole classes of bug gone.** No per-object free means no use-after-free and
  no double-free *within* the arena; the arena boundary also bounds leaks (see
  [the scratch-arena proposal](#proposed-the-two-tier-arena) and
  [determinism-and-observability.md](determinism-and-observability.md)).

The research roots: **Tofte–Talpin region inference** and **MLKit** (regions as a
GC alternative), **Cyclone** (regions made safe, an ancestor of Rust's
lifetimes). CkLang does not *infer* regions à la Tofte–Talpin — the region is the
actor, which the programmer already wrote — so it gets region benefits without
region-inference's notorious unpredictability.

## Proposed: the two-tier arena

> **Status: proposed.** Refines the committed per-actor arena; feeds the
> ownership-model design pass. Not yet locked in `../`.

A single arena per actor reclaims only on *death*. An actor that lives forever
(a `Singleton`) would then grow forever. The refinement is a **two-tier split**:

- **State arena** — backs the actor's `state` and anything that outlives a single
  message. Reclaimed on actor death (the committed behavior).
- **Scratch arena** — backs the transient allocation of *one message handler*,
  and is **reset to zero when the handler returns**.

The result: a handler that allocates heavily per message produces **no
steady-state growth** — the scratch cursor rewinds after each message. This is
the **frame allocator** pattern from game engines (a per-frame arena reset every
tick), applied per message. It composes with buffers
([buffers-and-spans.md](buffers-and-spans.md)): a `Buffer` used to build a result
lives in scratch; if its `freeze`d value escapes into `state` or a reply, that
value is promoted to (or copied into) the state arena / the message in flight;
otherwise it dies with the scratch reset.

The open question this raises — *which values escape the message?* — is exactly
the capability question, so the scratch-arena rule is co-designed with
[capabilities.md](capabilities.md): a value that is `freeze`d-and-returned or
`send`-moved escapes; everything else is scratch.

## Large objects and growth

Open, to settle in M1/M2:

- **Growth strategy.** A region that overflows its current block either grows by
  chaining a new block (keeps bump-allocation, costs locality across blocks) or
  by reallocating (keeps contiguity, costs a copy). Likely chained blocks with a
  large first block sized from `with_capacity` hints.
- **Large / out-of-line objects.** Very large allocations may bypass the bump
  region and be tracked individually for early reclaim. Pending.
- **The floor binding.** [runtime.md · the native floor](../../runtime.md#the-native-floor)
  is explicit that the arena allocator and the `send` transport are one
  big-bang — they land together in [R8](../runtime/R8-the-floor.md). M1/M2 here
  are the substrate view of that work, not a separable earlier stage.

## How this connects

- **[capabilities.md](capabilities.md)** — what may cross an arena boundary
  (`send`) and what becomes immutable-shareable (`freeze`).
- **[buffers-and-spans.md](buffers-and-spans.md)** — buffers allocate in the
  scratch arena and freeze in place; spans view arena memory without copying.
- **[determinism-and-observability.md](determinism-and-observability.md)** —
  arena-relative handles make heaps replay-stable; arena high-water marks are the
  leak signal emitted to the meta substrate.

## Slices

[M1 — Arena substrate](M1-arena-substrate.md) (bump alloc, per-actor, discard on
death) and [M2 — Scratch arena](M2-scratch-arena.md) (the two-tier split).
