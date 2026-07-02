# Decisions — the scheduler / execution model (owner, 2026-07-02)

**Status:** LOCKED (owner-dictated during the FS-cascade session, ahead of the
multi-actor phase — `plan.md` §3 row 14). This is the execution model
`Scheduler.ck` / `Mailbox.ck` implement. The remaining open point for that
phase is listed at the bottom; everything else here is settled.

## The model (owner's words, lightly structured)

1. **Cooperative yields.** An actor runs until it yields — a `send`, a
   `receive`-wait, or an explicit yield. No preemption; between yield points
   the running actor owns the machine.
2. **Writing into memory is sequential: ONE writer at a time, in a queue.**
   The scheduler's run queue IS the writer queue — **first come, first
   serve** (FIFO by arrival). Only the actor at the head executes (and
   therefore writes); all others are parked in arrival order.
3. **Two concurrent calls:** both yield at their send; **the first to
   schedule on the writer queue wins.** Delivery and processing order is
   arrival order, deterministically.

## What this composes with (existing locks)

- **No shared mutable memory** ([[project_memory_model]],
  [[project_send_is_serialize]]): each actor writes only its own arena; the
  one-writer rule makes even substrate-level writes totally ordered.
- **Determinism / record-replay** ([[project_no_gc]], the meta-diff
  contract): same source + same arrival order → same schedule → same meta
  stream. FIFO leaves no scheduler-internal nondeterminism.
- **`counter` (the phase gate):** N senders' increments arrive in queue
  order; the counter actor drains its mailbox FIFO; the final count and the
  event stream are deterministic.

## The parallelism model (owner, 2026-07-02 — same session)

**The "one writer" invariant is per-STATE, not per-machine.** The global FIFO
queue above is the *initial single-threaded implementation*; the model's true
serialization unit is the actor that owns the state — **an actor's mailbox IS
its writer queue.**

- **Joined state → exactly one actor → sequential by construction.** The
  counter is the canonical case: serializing increments through one mailbox
  is not a limitation, it IS what a counter means.
- **Independent work → scale out the number of actors + round-robin
  delivery = cheap parallelism.** N file-reader actors share nothing, so N
  can run truly in parallel (under a later parallel scheduler) with no
  locks — the language already forbids the only thing locks protect
  (shared mutable state).
- **The author's obligation:** write actors WITHOUT shared state — do not
  design joined state into what you want parallel. The language enforces the
  memory half (no shared mutable); state ownership is the design half.

## Implications (facts, not open questions)

- **This is an event loop** (owner framing, 2026-07-02): multiple actors run
  concurrently on a single core by cooperative interleaving. **Parallelism =
  multiple cores, one scheduler per core** — LOAD-BEARING for the language's
  future, but NOT on the roadmap yet. When it lands, the per-state
  writer-queue invariant above means it needs no new memory rules:
  send-is-serialize keeps that door open (actors may be remote; nothing in
  the model assumes shared memory).
- A `receive`-wait with an empty mailbox parks the actor off the writer
  queue; the blocking substrate is the `futex`/`epoll` syscall-table rows
  `plan.md` already reserves.

## Mailbox-full — DECIDED: raise, never backpressure (owner, 2026-07-02)

A `send` into a full `Mailbox<Msg, N>` **raises** (the LC10 model: trappable
by the sender; untrapped → the sender actor crashes with the reason on the
meta stream — which is also exactly the observable you want for sizing `N`).

**We are NOT creating backpressure** — parking a sender would interfere with
deterministic memory: the parked message must live *somewhere* while it
waits, which is unaccounted state outside every declared bound
([[project_bounded_collections]]: OOM/overflow is designed-in, never
emergent). A raise keeps the failure at the send site, immediately, with
memory exactly as sized. Composes with the four-failure-modes model
(`decisions-error-and-type-model.md` §0): capacity violation is a real,
possible problem — account for it with a `trap` or accept the crash.

## Run-to-completion-per-message — CONFIRMED (owner, 2026-07-02)

A `receive` slot is a **handler** the scheduler dispatches; handling one
message runs to completion; **"yield" = the handler returning.** There is no
stack switching, no continuation capture, no suspension machinery anywhere in
the runtime — the cooperative model is fully realized by ordinary calls and
returns (LC7 `CallIndirect` + the FIFO writer queue). Nothing in this section
is open: **the scheduler model is now fully decided.**
