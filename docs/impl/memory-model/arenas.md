# Arenas & static frame layout

How memory is laid out. CkLang has **no garbage collector** and, in the surface
language, **no allocator** ([principles.md · No GC](../../principles.md#no-gc)).
Memory is **static frame layout**: every binding is a fixed `(offset, size)` slot
in a region whose size the compiler computes ahead of time. An **arena** is the
**hard boundary around one actor's static frame layouts** — the wall that
nothing inside can reach past, and the unit against which out-of-memory is
measured.

## What "arena" means here

**Locked 2026-06-30.** An arena is **not** a heap and **not**, primarily, a
bump allocator. It is a *hard boundary* around the static frame layouts of one
actor:

- **It is a wall.** No value inside an actor can name or reach memory outside its
  arena. There are no raw pointers and no pointer arithmetic in the surface
  language to escape it (see [§ No pointers](#no-pointers-no-borrow-checker)),
  so isolation is structural, not policed at runtime.
- **It encloses frame layouts, not objects.** What lives inside is a set of
  statically-sized frames (the actor's state, each live call's frame, the
  mailbox). The arena is the sum of those layouts plus the boundary around them.
- **It is the OOM unit.** Out-of-memory is *arena-local and deterministic*: a
  given arena has a compile-time-known capacity, and overflow is a defined event
  against that one boundary — never a global, timing-dependent heap failure.

Everything below is what fills that boundary and how it is sized.

## Static frame layout, not a heap

The mental model is **1960s static allocation** (a FORTRAN common block), not a
modern arena:

- A binding such as `let foo: u16 = 12` does **not allocate**. It *names a slot*.
  The resolver already knows its `(offset, size)` within the enclosing frame.
- Because every size is known — primitives are fixed, records sum their fields,
  variants take the max of their cases, and every collection carries its maximum
  at the type level ([bounded collections](../../types.md#collections-carry-a-maximum-size),
  `List<Int, 12>`, `String<256>`, `Buffer<u8, 4096>`) — a behavior's entire
  footprint is a fixed layout computed at compile time.
- **Bump allocation is the degenerate case, not the model.** A cursor is only
  needed where allocation *count* is data-dependent within a bound, and even
  there the storage is a capacity-reserved slot (`N` elements pre-sized) plus a
  **length counter**. That length counter is the *only* dynamic memory state in
  the entire system.

So `int` is an `int` in a known slot, with no allocator overhead and no header —
the data-oriented-design payoff falls out of the layout being static.

## The committed core

- **One arena per actor.** Everything an actor lays out lives inside its own
  boundary. Actors share no mutable memory, so no arena is touched by two actors
  at once — the data-race-free actor model ([capabilities.md](capabilities.md))
  and the per-actor boundary reinforce each other.
- **Whole-arena reclaim on actor death.** When an actor terminates, its arena is
  dropped in one operation — no per-object frees, no tracing, no finalizer walk.
  Lifetime is *structural* (tied to the owning actor), per
  [types.md · Actor-bounded resources](../../types.md#actor-bounded-resources).
- **The compiler does alloc and free; the programmer never does.** There is no
  `malloc`/`free`, no `new`/`drop`, no borrow checker to satisfy. Bounds make all
  three unnecessary.

The lineage is **Erlang's per-process heaps** (each BEAM process owns its heap,
freed wholesale on death) for the *isolation and cheap-death* property, and
**FORTRAN static allocation** for the *layout* property. CkLang keeps the
per-actor isolation, replaces per-process GC with structural reclaim, and
replaces the heap with a computed layout.

## Arena size is computed by the compiler

**Locked 2026-05-28, sharpened 2026-06-30.** An actor's arena size is **computed
by the compiler** from the actor's reachable types — not configured, not
estimated, not user-annotated as a number. Bounds compose recursively (a record's
bound is the sum of its fields'; a variant's is the max of its cases'), and the
arena boundary is the sum of every live frame layout plus the scheduler / mailbox
overhead.

The consequence: **out-of-memory is a designed-in failure mode, not an emergent
one.** Either the bounds compose to fit and the actor cannot OOM by construction,
or the compiler rejects the actor declaration with the offending field cited. The
runtime [`Panic::raise(OutOfMemory)`](../runtime/R11-oom-panic-upcall.md) fires
only on an explicit overflow (a `Buffer<T, N>` filled past `N`, a recursion bound
exceeded), never because a hidden allocation failed.

## Three nested bounded regions

**Locked 2026-06-30.** An arena is sized by three bounds, each declared at its
natural scope, each enforcing a separate boundary:

| Region | Bound | Declared where |
|---|---|---|
| **Call stack** | recursion / call-cycle depth | the function (code); the declared recursion-depth bound — spelling **`fn rec<N> name(...)`** (owner-decided 2026-07-01). `rec<N>` reserves **N+1 frames** (the initial call + N re-entries): `fn rec<10> fib(...)` ⇒ 11 frames. A non-recursive `fn` is depth 0 (1 frame). **Implemented 2026-07-01 (FS5.2):** the parser accepts the `rec<N>` marker between `fn` and the name; the resolver runs a call-graph cycle check (every cycle must declare a bound — **E0901** otherwise; a `rec<N>` on a non-recursive fn is **E0902**); and the arena sizing multiplies the recursive frame by `N+1`. Runtime overflow (`Panic::raise(StackOverflow)`) is still deferred to FS9. |
| **Call-slots** (per actor entry) | concurrent in-flight calls allowed into an entry | the actor's entry point |
| **Actor instances** | concurrent instances / pool size | configuration (deployment) |

The per-actor arena is itself `state region + (concurrent_entries × call stack) +
mailbox`. The marquee property follows:

> **Total system memory = `Σ over actor types (max_instances × per_actor_arena)`,
> and every factor is a declared number — so the maximum RAM the whole system can
> ever use is known before it runs.**

This is the AI-first payoff: "how much can this ever consume?" has a static
answer, computed at build + config time, not discovered under load.

## Stack discipline, not a scratch reset

The transient memory of a behavior is **a bounded call stack**, not a per-message
arena that resets. A frame's slots free when the function returns — *return is
the free*. Because every recursion bound is declared, the deepest reachable call
chain gives a static stack size; there is no cursor to rewind and no reset
boundary to design.

**Recursion sizing (FS5.2, implemented 2026-07-01).** The call graph is condensed
to its strongly-connected components, and each SCC is priced:

- A **non-recursive** function contributes its frame once.
- A **direct self-recursion** (`fn rec<N> fib`) contributes `frame × (N + 1)`.
- A **mutual / transitive cycle** (an SCC of more than one function) contributes
  `(Σ of the cycle's frame sizes) × (maxₖ Nₖ + 1)` — the cycle body repeated
  `N + 1` times. When the members declare **different** bounds, the **maximum**
  `N` in the cycle is taken: a conservative over-approximation (the deepest any
  single traversal can reach), chosen so a sizing can never *under*-count a
  reachable depth. One declared bound anywhere in the cycle satisfies the
  safety rule (E0901); the sizing then uses the maximum of whatever bounds are
  present.

The whole call stack is the longest weighted path over the SCC-condensation DAG
(a live stack holds one active chain, so it must fit the *heaviest* path, not the
sum of all frames). The recursion "frame" is the activation record — modelled by
the function's parameter slots on the run path, where body-local types are not
yet computed (the honest lower bound, never a fabricated number). This lives in
`ck_types::deepest_chain_rec`; the safety check is `ck_types::analyze_recursion`.

Two tiers remain, but they fall out of ordinary stack/heap-of-state structure:

- **State region** — backs the actor's `with`-state and anything that outlives a
  message. Reclaimed on actor death.
- **Call stack** — backs the transient layout of in-flight calls. Each frame is
  freed on return.

> **Bootstrap state layout (MA3c-2a, implemented 2026-07-05).** The state
> region's first realization: an actor's `state { field: T = default, … }`
> block lays **one word per field at the base of the actor's arena bump
> space** — bytes `16, 24, …` (right after the bootstrap `Arena.ck`'s two
> header words: word 0 cursor, word 1 capacity), in declaration order. The
> spawn-side init *reserves* the block by writing the cursor to `16 + 8·n`
> before the `spawn` body runs; that cursor value is the **post-state
> watermark** the per-dispatch arena reset
> (`decisions-scheduler-model.md` · "Per-dispatch arena reset", MA3c-2b)
> rewinds to — state below the watermark, per-message transients above.
> Reads/writes are word loads/stores off the region base (`spawn` reaches
> it through the current-arena cell; a `receive` handler through its first
> ABI word); `with mut` is the write. Bootstrap field widths are one word
> (`Int` / opaque handles); wider state rides MA4's codec.

A `Buffer` used to build a reply lives on the stack; if its `freeze`d value
escapes into `state` or a reply it is moved into the state region or the outgoing
message ([capabilities.md](capabilities.md) decides *what* escapes), otherwise it
dies when its frame returns. This is the **frame-allocator** pattern from game
engines, but driven by call/return rather than a per-tick reset.

## Concurrency, suspension, and call-slots

More than one call can be in flight in a single actor **only if a call can
suspend** — e.g. it `ask`s another actor and awaits the reply. The actor stays
single-threaded; it interleaves in-flight calls at suspension points.

- **Call-slots are a free-list of fixed-shape frames.** An entry that allows `N`
  concurrent calls reserves `N` identically-shaped slots. Because every slot has
  the *same* static shape, occupancy is a bitmap, "clean and reuse" is clearing a
  bit, and **fragmentation is impossible** — the cleanest possible reusable
  region, and a direct consequence of manifest typing + bounds.
- **Soundness invariant (required):** a call **may not hold `with`-state across a
  suspension point.** State is read/committed between suspensions, never parked
  across one. Otherwise two interleaved calls race on the actor's state —
  cooperatively reintroducing exactly what the actor model exists to forbid. (How
  this is *enforced* is open; see [capabilities.md](capabilities.md) and M4.)

## Overflow is one concept at three boundaries

**Locked 2026-06-30.** Every region is bounded; **none grows**. "Overflow" is a
defined, observable event at each boundary, not absorbed into a growing buffer:

| Boundary | When full | Effect |
|---|---|---|
| Call stack | recursion depth exceeded | `Panic::raise(StackOverflow)` — a **defect** |
| Call-slots | no free slot for a new in-flight call | **declared policy** (see below) |
| Mailbox | `Mailbox<Msg, N>` full | `send` is **fallible** — surfaced at the *sender* |

**The message bus is bounded.** There is no unbounded queue: the mailbox is a
bounded collection (`Mailbox<Msg, N>`) and part of the actor's static footprint,
exactly like a `List<T, N>`. An unbounded bus would break all three of the
model's guarantees at once — computable RAM, deterministic replay, and visible
failure — so it is rejected.

**Backpressure-as-buffering is rejected.** The thing that "never ends well" — an
elastic queue that hides overload by growing, turning a capacity problem into a
deferred, timing-dependent latency bomb — is incompatible with this model.
Saturation is instead made a **first-class, immediate, observable event on the
[meta substrate](../../meta-substrate.md)**, with the replayable envelope in hand
([send-is-serialize](capabilities.md)). The pressure lands on the *caller* as a
return value, not in a hidden buffer.

**Determinism comes from recording order, not from avoiding the queue.** Given
the recorded message order ([R12](../runtime/R12-deterministic-replay.md)),
mailbox occupancy is a pure function of order, so "the mailbox filled here"
reproduces exactly on replay.

Two decisions here are **still open** (spelling, not principle):

- **Call-slot overflow policy**, per entry: *scale out* (spin another actor) or
  *crash + supervisor restart* (sound because the in-flight envelopes are
  replayable). Queue/backpressure is deliberately **not** a default. A stateful
  entry cannot scale out transparently (a second instance has its own state), so
  for stateful entries the realistic policy is crash-and-supervise.
- **What a full-mailbox `send` does**: lean toward an **error-return at the send
  site** (the caller can retry within its own bound, shed, or reroute) over a
  stack-breaking raise. Pending [actors.md](../../actors.md).

## No pointers, no borrow checker

The surface language has **no pointer arithmetic and no raw pointers**. The floor
still computes `base + offset` to reach a slot, but the safety invariant on every
such access — `offset + size ≤ arena.len` — is **discharged statically by the
type system**, because all sizes and offsets are known at compile time. A
general-purpose allocator cannot make that claim; this model can.

So CkLang reaches Rust-level memory safety with **neither a GC nor a borrow
checker**: bounded-everything makes pointer arithmetic unnecessary, and with no
pointer arithmetic there is nothing for a borrow checker to police. The unsafe
required to implement the floor is correspondingly minimal and mechanical (see
[the runtime floor](../runtime/R8-the-floor.md) and the `ck_rt` unsafe policy).

## Large objects and growth

Open, to settle in M1/M2:

- **Oversized actors.** If the composed bound exceeds a configured per-actor
  ceiling, the compiler rejects the actor (the designed-in OOM above). Whether a
  region's *pages* come from the OS in one block or a chained block list is an
  implementation choice below the boundary — it does not change the static size.
- **Out-of-line large values.** Very large single values may be tracked
  individually below the bump layer for early reclaim. Pending; never a managed
  heap.
- **Iteration-local slot reuse (escape analysis) — deferred (owner,
  2026-07-03).** Under the static-layout model a `for` / `while<N>` body's
  values are frame slots reused every pass; extending that reuse to
  arena-allocated values (runtime `String`s, list buffers) requires proving
  the value does not **escape** its iteration (no store outward, no append to
  a longer-lived collection, no send). That escape analysis is scheduled
  **after multi-actor lands** (`counter`, plan row 14d). Until it lands,
  arena sizing prices a loop body's arena-allocation sites × the declared
  bound (`while<N>` → N, `for` → the iterable's bound) — conservative, never
  assumed reuse. **The ×N pricing LANDED at MA1.2 (2026-07-03):** the pass
  records the product of the enclosing loops' declared bounds on every
  arena-allocation node it emits inside a loop (`floor_ir::Body`'s
  alloc-factor side-table), and `ck_lower::arena::frame_alloc_footprint`
  scales the site's `type_size` by it — e.g. a `List<Int, 4>` buffer (8-byte
  handle + 4×8 elements = 40 B) inside a `while<8>` prices 320 B; nested
  loops multiply (a site under `while<3>` inside `while<4>` prices ×12); a
  `while` CONDITION's sites price ×(N+1) (it runs once more than the body);
  an unbounded component (a bare `String`) stays honestly unbounded — ×N of
  unbounded is unbounded. `FrameAlloc` slots stay ×1 by construction
  (Cranelift stack slots reuse per iteration). Exact-byte unit tests:
  `ck_lower/src/arena/tests.rs` (the FS5.1 style).
- **The floor binding.** [runtime.md · the native floor](../../runtime.md#the-native-floor)
  is explicit that the arena machinery and the `send` transport are one big-bang
  — they land together in [R8](../runtime/R8-the-floor.md). M1/M2 here are the
  substrate view of that work, not a separable earlier stage.

The research roots remain: **Tofte–Talpin region inference** and **MLKit**
(regions as a GC alternative), **Cyclone** (regions made safe, ancestor of Rust's
lifetimes). CkLang does not *infer* regions — the region is the actor and its
bounds, both already written — so it gets the region benefits without
region-inference's unpredictability.

## How this connects

- **[capabilities.md](capabilities.md)** — what may cross an arena boundary
  (`send` moves), what becomes immutable-shareable (`freeze`), and the
  no-state-across-suspension invariant the move checker must enforce.
- **[buffers-and-spans.md](buffers-and-spans.md)** — buffers build on the call
  stack and freeze in place; spans view arena memory without copying.
- **[determinism-and-observability.md](determinism-and-observability.md)** —
  arena-relative handles make heaps replay-stable; recorded message order makes
  mailbox occupancy replay-stable; high-water marks are the leak signal on the
  meta substrate.

## Slices

[M1 — Arena substrate](M1-arena-substrate.md) (the boundary + static layout,
per-actor, discard on death) and [M2 — Scratch arena](M2-scratch-arena.md)
(reframed: the state-region / call-stack split and call-slot free-list).
