# The Runtime

This is the contract for the **runtime** — the execution engine beneath the program substrate. [principles.md](principles.md#the-two-substrate-runtime) describes the *two substrates* (program + meta); [actors.md](actors.md) describes the actor model the program is written in. This document describes what runs that model: how an actor becomes machine code, and what irreducible native core sits underneath.

It is organized top-down. First the model the language exposes (one: the actor). Then how the compiler lowers it (three forms). Then the floor — the small native core that the cheapest lowerings never touch and the most expensive ones require.

## One semantics, plural lowerings

> **"Actor" is the only execution model the language exposes. How an actor *compiles* is the compiler's job, and it picks the cheapest form that preserves the observable semantics.**

There is no second concept for "lightweight thing that isn't worth being an actor." Everything — a stateless time lookup, a local string builder, a concurrent HTTP handler — is an actor in the source. The cost differences live entirely in the lowering, not in the model. This is the zero-cost-abstraction discipline applied to concurrency: you write everything as actors and pay only for the machinery a given actor actually uses.

The constraint on the compiler is the **as-if rule**: a lowering may strip machinery (a mailbox, a scheduler slot, a message allocation) only if it can prove that nothing *observable* depends on it. The observable contract a lowering must preserve is:

- **State isolation** — no actor's state is reachable from another except by message.
- **Message ordering** — for concurrent actors, the order guarantees of the mailbox.
- **The supervision boundary** — a failure stays contained where the source says it does.
- **Meta-event emission** — the [meta substrate](meta-substrate.md) sees the same semantic operations regardless of lowering.

If a lowering would change any of those *as observed*, it is not permitted.

## The actor lowering taxonomy

The compiler classifies each actor into one of three lowerings, from cheapest to fullest:

| Lowering | Compiler proves… | Compiles to | Mailbox | Scheduler slot | Example |
|---|---|---|---|---|---|
| **Native leaf** | stateless, synchronous, wraps a single foreign call | an inlined native / OS call | no | no | `Time::now`, `Rand::next` |
| **Synchronous local** | has state, used synchronously by one caller, never runs concurrently | a direct call into its behavior; state is a held struct | no | no | a local string builder, a scoped parser |
| **Concurrent** | spawned, multi-sender, runs in parallel, or independently supervised | a full message-passing actor on the scheduler | yes | yes | an HTTP request actor, the `RuntimeMeta` aggregator |

The classification is **compiler-inferred** from observable properties, with `spawn` as the explicit "I want this to run concurrently" signal. This maps onto the surface distinction the language already has:

- A provider invoked synchronously via `Effect::op(...)` (the provider this effect resolves to for this build) is a request-reply → **Native leaf** or **Synchronous local**.
- A `spawn`ed actor you `send` to is independent → **Concurrent**.

Because each effect resolves to exactly one provider for a given build — its sole implementation, or the one the environment's config selects (see [effects.md](effects.md#resolving-an-effect-to-a-provider)) — the compiler knows the concrete provider at every call site, so it knows that provider's lowering. `Time::now` lowers to `clock_gettime` with no message, no mailbox, no scheduling hop — and the source still reads as an ordinary effect call.

### What the taxonomy buys

- **Go-speed is reconciled with "everything is an actor."** You pay mailbox + scheduler cost *only* for the Concurrent tier. The uniform model has zero overhead where there is no concurrency.
- **Cost stays predictable from source.** The lowering is a function of the statically-known provider, not of hidden runtime state. An AI (or human) reading the call site can resolve the effect to the provider declaration it binds — directly named, the sole implementation, or the config-selected one — and know whether a call is a syscall or a real message.
- **Replay scope shrinks.** Only Concurrent actors introduce scheduling non-determinism. Native-leaf and synchronous-local calls are deterministic. The replay seed (see [editor.md](editor.md)) need only record Concurrent message ordering, not "everything."
- **Observability is constant across tiers.** A Meta event fires for `Time::now` even though no message is materialized. The substrate observes the *semantic operation*, not the *physical message*. Lowering changes the machine code; it never changes what the meta substrate sees.

## The native floor

Beneath the lowerings is a small native core — **the floor**. The floor is not "the non-actor code." It is the machinery that the **Concurrent** tier requires in order to exist: a scheduler to run actors, mailboxes to receive on, carrier threads, stacks, arenas. Native-leaf and synchronous-local actors are just compiled code; they never touch the floor. **The cheaper an actor can be proven, the less of the floor it needs.**

### The rule for what lives below the floor

A thing is **floor** if it is what an actor is *made of* or *run by* — never the actor itself. Three phrasings of one rule, each a different angle on the same line:

- **Regress (control):** you cannot schedule the scheduler *with* the scheduler.
- **Composition (data):** you cannot put a mailbox *inside* a mailbox.
- **Physical (OS):** there is no CkLang expression for "ask the kernel for a page."

The composition phrasing has the cleanest proof: an actor's mailbox **is** a buffer (a queue). If a buffer were an actor, that actor would need a mailbox — which is a buffer — which would need a mailbox, forever. The mailbox alone forces a floor: a layer whose buffers are *just buffers*.

Where the regress bottoms out was decided at the multi-actor phase
(owner, 2026-07-05 — `decisions-scheduler-model.md` §"The scheduler is an
actor") and then **relocated** by the per-actor tick (decision D4): there is
**no kernel cycle and no loop-head**. The floor's whole share of "scheduler"
is the ONE sanctioned non-1:1 grain — the recurring tick, `Floor::tick`
(`setInterval`-style), registered by each actor in its own generated
`ck_start`. The back-edge is the OS timer, not a compiler-emitted loop.
Everything above that — the drain policy, the tick
registration and its `defer`red teardown, the state — is an **ordinary
CkLang actor** (`actor Scheduler`), driven by `Clock::tick` messages into
its own mailbox like any other actor. The scheduler you can observe is an
actor; the cycle that runs it is floor.

### The floor's vocabulary

The floor's nouns are exactly the parts an actor is composed of:

| Floor noun (below) | CkLang noun (assembled above) |
|---|---|
| memory region (from page-map) | actor = arena + stack + mailbox + state + behavior |
| buffer / queue (the mailbox) | message = an owned typed value |
| stack (the actor's call stack) | effect = a compile-time-resolved call |
| arena (region + bump pointer) | supervision tree |

The left column has a **safe face** one layer up: an actor holds a safe `Buffer`/`Bytes` stdlib value, whose *guts* are a floor raw-region. The actor never touches the raw region. This left column is also the [no-GC memory model](effects.md#allocctx--the-marker-exception): the arena is the floor primitive the `Alloc<Ctx>` marker effect provides, and "ownership-transfer on `send`" is the message transport moving an owned value from the sender's arena into the receiver's. The floor and the memory model are one layer seen through two lenses — *composition* (buffer-can't-be-an-actor) and *lifetime* (no-GC).

## FFI is not the floor

Crossing into foreign code (Rust during bootstrap, libc, or a raw syscall) splits into two parts, and only one is floor:

1. **The crossing itself** — the bare capability to execute foreign machine code. This cannot be an actor (physical criterion); it is a floor **intrinsic**, the same family as `syscall`.
2. **A foreign function wrapped for use** — `File::read`, `Net::send`, a DB call. This is request-reply at a boundary, with state, failure, and a lifecycle. It **is** an actor. Its behavior *uses* the crossing intrinsic, but the actor itself sits above the floor.

So the foreign calls a program makes split by **what the call is for**:

| Foreign call | Lives where | Why |
|---|---|---|
| **I/O** — File, Net, Proc, DB | an **actor** (an effect provider) | a request-reply the program consumes; wants supervision + observation |
| **Machinery** — page-map, thread-spawn, park/wake | the **floor** | it *builds the thing an actor is made of*. A page-map actor would need memory to exist, but page-map is what *provides* memory. Regress. |

The payoff is an AI-first one: because I/O calls are actors, **the program's entire interaction with the outside world becomes messages** — every file read and socket write is a `MessageSent` / `MessageReceived` pair in the meta substrate. The OS boundary stops being a blind spot. The only thing the AI cannot observe shrinks to the nucleus (scheduler + allocator + carriers + the crossing intrinsic) — which has almost no program logic in it to get wrong.

## The floor's two interfaces

The floor is not invisible-and-below-only. It has two privileged interfaces:

- **Downcalls (CkLang → native):** `alloc`, the message-transport primitive, the crossing intrinsic.
- **Upcalls (native → CkLang):** the scheduler, allocator, and transport must *push* their bottom-most events into the meta-supervisor's mailbox, and an OS fault must be **injected as a first-class panic** into the requesting actor.

The upcall is how two committed features actually work. **OOM as a first-class failure** is the allocator upcalling a panic on page-map failure instead of aborting. **Deterministic replay** is the scheduler recording its ordering decisions via an upcall.

This refines the "no privileged runtime carve-out" line from [principles.md](principles.md#turtles-all-the-way-down). That line holds **above the floor**: `Meta` is an ordinary effect, the meta-supervisor an ordinary actor, no magic builtin for users. But the floor itself necessarily has a small, *closed* set of privileged upcalls that seed the bottom of the event stream. Having privileged hooks is what it *means* to be the floor. The honest statement is: **no privileged intrinsic above the floor.**

## Bootstrap reality vs. destination

"Below the floor" means "not an actor / not in the effect system" — it does **not** mean "written in a foreign language." That is a separate axis, and as of **FS8 the swap on it has landed**:

- **Was (pre-FS8):** there was no CkLang backend, so the floor was a Rust runtime library (`ck_rt`) reached by FFI. Forced, not chosen.
- **Now (FS8, landed):** the floor is **CkLang**. The floor stdlib units (`Supervisor.ck`, `Mailbox.ck`, `Clock.ck`, `Tick.ck`, `Meta.ck`, `Arena.ck`, …) are ordinary CkLang source, lowered HIR → Floor IR → Cranelift → a freestanding **Alpine** ELF like everything else. `ck_rt` is deleted; there is **zero Rust in the binary**. The only native part is the closed set of pure 1:1 `intrinsic.<op>` emissions — the raw syscalls (`clock_gettime`, `openat`, `write`, `nanosleep`, the socket family), the `Memory` machine-ops and the scalar ISA — plus the one sanctioned non-1:1 grain, `Floor::tick`. (`Scheduler.ck` was deleted at `4f918d37`; there is no kernel cycle — `decisions-scheduler-model.md`.) **Rust is now only the compiler.**

This is the **freestanding, self-hosted floor** (Go's model: a backend that emits machine code and makes raw syscalls, with the scheduler and allocator written in the language itself) — *not* assembly transpilation, which is strictly dominated by having a real backend.

The axis principle still governs the one migration left *inside* the floor: some boot/entry sequences are still **hand-built as Floor IR by the driver** (Rust calling `BodyBuilder` at compile time) rather than written as CkLang **source** — the same layer expressed in the wrong place, lowering to identical assembly. Design and move them **as CkLang source** (`Bootstrap.ck`), so the layer boundary never depends on where the IR was authored. (The remaining horizon swap — the *compiler itself* in CkLang — is a separate goal, not this axis.)

### The irreducible intrinsics

Run the physical criterion strictly and the truly foreign-to-the-language part collapses to roughly three primitives:

- **cross-to-foreign-code** (the FFI / `syscall` capability)
- **page-map** (`mmap`), the bottom of the allocator
- **raw typed storage** (unsafe, used *only* inside the arena allocator's guts)

Everything else the floor does — schedule, transport, park/wake — is built on these three and is self-hostable in CkLang.

## Open sub-questions

Tracked in [open questions](open-questions.md); not yet locked.

- **The as-if contract.** The four observable properties a lowering must preserve (state isolation, message ordering, supervision boundary, meta-events) are stated above; the precise proof obligations a lowering must discharge before stripping a mailbox or a scheduler slot need formalizing. This is the load-bearing artifact — the three tiers are its consequences.
- **Inferred vs. declared lowering.** The tier is compiler-inferred with `spawn` as the explicit concurrency signal. Open: whether the user ever needs to *force* a tier (e.g., force concurrency off, or force a single-op provider to remain a real actor for observability), and how that interacts with cost-from-source predictability.
- **Self-hosting the floor as a stated goal.** Whether to promote "the floor is self-hosted CkLang + a tiny intrinsic set" to the aspirational set (alongside Go-speed and actor-only), which would forbid convenient-but-un-self-hostable code from creeping into the Rust floor in the meantime — or keep it as "nice if it happens."
