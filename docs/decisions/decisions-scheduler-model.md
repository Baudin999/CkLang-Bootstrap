# Decisions — the scheduler / execution model (owner, 2026-07-02)

**Status:** LOCKED, **NOT IMPLEMENTED**. Every decision below is still settled
and unchanged — the current actor re-architecture plan implements most of
them directly. What is stale is the *implementation* status this header used
to claim:

- **Implemented** at `5654a8dc` (2026-07-05, MA3c-2b): the kernel cycle
  (`Scheduler::cycle`, then billed as "the one sanctioned floor form — ISA
  grown to 23"), `Scheduler.ck` as pure-CkLang policy, the tick lifecycle, and
  the per-dispatch arena reset ran end to end, gated by
  `tests/corpus/scheduler_tick`.
- **Removed** at `4f918d37` (2026-07-24), deliberately, as part of the
  message-routing slice: `Scheduler.ck`/`.ckh` deleted whole (including the
  "cycle" row), and `Mailbox.ck` lost its actor-facing half
  (`Mailbox::install::<T>()` and the `Mailbox<T>` newtype are gone; only
  `Mailbox::install_raw` remains). **No implementation of this model exists
  today.** The gate that proved it was parked, and at T16 (2026-08-12) was
  **rewritten rather than revived**: its kernel premise is dead, but its stated
  thesis — "no `fn main` drives anything, the recurrence is MESSAGES ARRIVING" —
  is what the per-actor tick delivers, so it now runs as
  `tests/corpus_test_run/receive_recurs` (see `tests/corpus_parked/README.md`).
- The 2026-07-10 floor ruling made the removal permanent — "there is no
  scheduler cycle / loop-head" (`CLAUDE.md`, "the floor is tiny"). The cycle
  leaf this file called the one sanctioned non-1:1 floor grain and "ISA grown
  to 23" does not exist in the floor ISA and is not coming back.
- "Remaining unbuilt piece: `send` lowering" (below) has since landed
  (`4f918d37`; `corpus/send_lowers`).
- **Superseded by:** the per-actor tick design — decision **D4** in
  `reports/actors/report.html`: one `Floor::tick` per actor, registered in
  `spawn` and deregistered in a `defer`; the actor services its own mailboxes
  directly, with no central scheduler actor and no writer queue. **The cycle
  leaf stays dead** (decision **D7**, same report) — its replacement is the OS
  timer, not a restored floor intrinsic and not a CkLang loop.
- **"D4 is blocked on a seam that does not exist" — WITHDRAWN** (finding
  recorded 2026-08-11 on branch `actors-tick`, disproven and withdrawn
  2026-08-12; **D4 itself was never touched and is still LOCKED**). The
  original finding argued two things and both are dead:
  1. **"`Floor.tick`'s handler would be `Function<Unit>`, and `Types.ck`
     records that type as compile-time-only with no runtime representation, so
     it cannot exist."** Disproven by probe at `172116e0`: `Fn(..) -> T` is
     already writable in type position — a `tick(handler: Fn(Region, Int) ->
     Int, cell: Region, id: Int, interval: i64) -> TickHandle =
     intrinsic.tick(handler, cell, id, interval)` leaf, added to
     `tests/corpus/stdlib/Floor.ck` + `Floor.ckh`, passes `ckc check` clean
     today. `Ty::Fn` exists (`ck_types/src/ty.rs`), renders as `Fn(..) -> T`
     (`ck_types/src/render.rs`), and is already
     `unsizable(path, "Fn", UnboundedReason::Opaque)`
     (`ck_types/src/arena_size/mod.rs`) — the "no runtime representation"
     property the finding worried about is already enforced by the arena-size
     law, not missing. `Types.ck:68`'s "no syntax yet" prose is stale (a
     separate slice corrects that file); it was never a language gap. With
     the leaf declared, resolve, typecheck and the HIR→Floor IR lowering all
     pass — the only failure left is `CodegenError::Unsupported`
     (`ck_codegen/src/lib.rs`, raised in `ck_codegen/src/call.rs`), i.e. the
     missing piece is the emitter arm for opcode `tick`, not a language gap.
  2. **"The grain admits exactly one inlined loop at one site per program; a
     second registration nests inside the first and never returns."**
     Contradicted by the floor's own text: `Floor.ck` (~lines 206-213) and
     `plan_intrinsics.md:109-118` say the tick does **not** run a loop — it
     *registers* `handler` to fire every `interval` and **returns
     immediately**, handing back a `TickHandle` for teardown (`setInterval`
     semantics). Registration returns, so nothing nests and no actor stalls
     another. Its corollary fails with it: routing a timer entry to an actor
     does not need `desugar_actors` (which runs per file during module
     discovery) to generate a program-wide match — **codegen** does that, and
     codegen sees the whole program: one `ObjectModule` per program, with the
     reachable function list assembled in the driver
     (`ck_driver/src/compile/fn_main.rs`). The compiler numbers registration
     **sites**, which codegen can see, not actor **kinds**, which the
     per-file desugar cannot.

  What survived unweakened: the no-fn-pointer lock. `plan_intrinsics.md` §2a's
  citation was accurate and remains in force — the codegen arm for `tick`
  must still be a direct call selected by registration-site index, never a
  stored function pointer. The finding's *inference* from that citation
  failed, not the citation or the lock. `"tick"` was already in the
  floor-drift lock's sanctioned opcode set
  (`ck_driver/tests/architecture/floor.rs`) before this correction and stays
  there unchanged — declaring the leaf widens nothing.

  What the finding got right and is NOT withdrawn: the receive-less root's
  registry pump really did fake a whole-program view with a page-local text
  scan of one `spawn` body, and an actor started inside a `receive` really was
  registered, addressable and never dispatched (probed at `f604d978`: a
  root → child → grandchild app printed the child's line, never the
  grandchild's, then tripped `IterationBound::Exceeded` on the pump). That
  defect was real, and the drive is what fixed it.

  **Status: D4 is IMPLEMENTED (T13, 2026-08-12).** Every actor with a receive
  set registers one `Floor::tick` in its own generated `ck_start` and drains
  its own mailboxes; the pump and its page-local scan are deleted, and
  architectural rule R10 (`ck_driver/tests/architecture/actors.rs`) keeps them
  deleted. The dispatch is a static compare chain over the registration-site
  index to a DIRECT call — the no-fn-pointer lock held by construction. Gated
  end to end by `tests/corpus_test_run/actor_grandchild`.
- The original header's "work is on branch `wip`" line is deleted rather than
  updated. A decision doc that names a working branch dates itself the moment
  that branch merges; `git log` answers where the work happened, and this file
  answers what was decided.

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
returns (LC7 `CallIndirect` + the FIFO writer queue).

## Loops, `Clock::tick`, and the park — DECIDED (owner, 2026-07-02)

**Recursion-only looping is not enough** — the language gets `for` and
`while` (LC9's loop half pulled forward into the MA ladder). Composition with
the bounded-everything lock ([[project_recursion_bounds]] — every cycle
declares its max):

- **`for`** iterates a bounded range / bounded collection — bounded by
  construction.
- **`while<N>`** carries a declared bound, the iterative twin of `rec<N>`.
  There is NO unbounded loop construct: **anything that wants to run
  indefinitely is not a loop — it is a scheduled actor.**
- **Why (owner's words):** a `while (true)` at our speeds would burn the CPU
  down. Indefinite execution lives in exactly ONE place — the scheduler's
  park — never in user code, never spinning.

**`Clock::tick`** — periodic message scheduling: "every 100 ms, send `Tick`
to actor X". The timer queue is scheduler state; a DUE tick enqueues an
ORDINARY message (FIFO, the normal mailbox path — no special delivery, so
determinism and the meta stream are untouched). This is the tick
stone in its real form, and the MMO server's ~20 ticks/s driver.

**`wait` — the scheduler's park, not a user primitive.** No runnable
messages + pending timers → `nanosleep` (syscall **35**, joining the per-OS
table beside `clock_gettime` **228**) until the next due tick; no timers and
no messages → drain-exit (the `counter` case). The kernel sleeps; nothing
spins. Sockets later upgrade the park to `epoll_wait` — same seam, one table
row. Bonus paid by the same wiring: `clock_gettime` retires the meta-stream
**timestamp-0 residue** — events get real timestamps.

### The tick lifecycle — DECIDED (owner, 2026-07-03; recorded at MA3b)

**A tick registration is stopped and cleaned in a `defer`.**

- `let t = Clock::register(clock, interval, mailbox, msg); defer
  Clock::deregister(clock, t);` — the `Supervisor.ck` teardown precedent
  (`defer teardown(arena, capacity)`): the `defer` runs on BOTH exits,
  normal and crash, so the registration is deregistered either way — **no
  orphaned tick outlives its actor.**
- **tick→defer is the canonical initialization pattern for long-running
  processes**: register the recurring work up front, `defer` its teardown,
  and everything in between is ordinary bounded code.
- **The recurring tick is what makes the scheduler self-draining**: each
  wake is a bounded drain (park until due → the due ticks enqueue as
  ordinary messages → drain the mailbox → park again). Indefiniteness
  lives ONLY in the park — this section's `while<N>` rule composed with
  `Clock::tick`, stated as the lifecycle law.

Implemented at MA3b (`Clock.ck`: `register` returns the entry index — the
handle `deregister` takes; `tests/corpus/clock_tick` demonstrates the
pattern with `fn main` driving the queue directly, the scheduler being
MA3c's).

## Per-dispatch arena reset — DECIDED (owner, 2026-07-03)

**At the end of each dispatch** (run-to-completion of one message), the
scheduler **resets the actor's arena cursor to the post-state watermark**:
everything above the actor's persistent state region is per-message
transient and is reclaimed wholesale — the message-boundary twin of
despawn's whole-arena reclaim. Sound by the model, not by analysis: no
state survives across suspension except the state region
(capabilities.md), so nothing above the watermark can be live.

**Exception — awaited conversations (owner's words):** when a dispatch
genuinely **awaits a value from another actor** before moving on, the
reset is deferred until the awaited continuation completes. The owner's
model: *a cycle with multiple tagged pointers awaiting cleanup* — the
signal to clean is the end of the logical function, exactly the `defer`
rule (`defer` runs when the function ends; it is why the keyword was
important). The reset rides that same end-of-scope signal, scheduler-owned
— and is implementable AS the dispatch wrapper's `defer` (the
`Supervisor.ck` teardown precedent). No surface await construct exists
yet; when one lands, its conversation frame pins the watermark for its
duration.

Consequences: a long-lived actor's arena footprint is `state + max
single-conversation transients`, not the sum over its lifetime;
`ArenaHighWater` measures per-conversation peaks; the deferred
escape-analysis slice (post-MA4) covers only reuse WITHIN a
message/conversation.

## Multi-period catch-up — DECIDED: coalesce + re-anchor (owner, 2026-07-05)

When a tick's caller stalls past more than one interval, `Clock::check_due`
fires the entry **ONCE** and **re-anchors**: `next_due = now + interval`.
Missed periods are **skipped, never delivered as a burst**.

- **The documented tradeoff (owner chose this with eyes open):** the tick
  count under a stall is LESS than `elapsed / interval` — a consumer that
  needs elapsed time reads `Time::now()`, never counts ticks. What the
  coalesce buys: a post-stall burst is exactly the load shape that fills a
  mailbox at the worst possible moment (mailbox-full = raise, above), and a
  tick means "periodic wake", not "one message per elapsed period".
  Re-anchoring is self-healing: one late fire, then the cadence is clean
  again.
- **Supersedes the MA3b bootstrap behavior** (`next_due += interval` per
  fire, missed periods draining one-per-pass as late back-to-back ticks).
  MA3c changes `Clock.ck` accordingly; the at-most-once-per-pass and
  registration-order laws are unchanged.

## The scheduler is an actor — DECIDED (owner, 2026-07-05)

**The scheduler is an ORDINARY CkLang actor, not a special floor unit with
its own loop.** Its recurrence is `Clock::tick` sending a message into its
own mailbox — messages arriving are the engine; no `while<N>` is anywhere
near the scheduler's lifetime. The owner's sketch (pseudo-code, the shape
to grow into):

```
data SchedulerMessage {
   Tick,
   ...
}

actor Scheduler {
  state {
    clockTickHandle
  }

  spawn() -> Unit {
    defer {
      clockTickHandle.destroy();
    }

    clockTickHandle = Clock::tick(() => send(SchedulerMessage::Tick), 20);
  }

  receive<SchedulerMessage::Tick>() {
     // drain, etc
  }
}
```

The laws this fixes:

- **Everything stays inside CkLang.** State, spawn, teardown, drain — all
  ordinary actor code. The scheduler holds no privileged logic.
- **Receive has ONE unique slot per message type; an actor may declare
  multiple receive slots.** The per-actor dispatch is a tag → handler
  table.
- **The tick is the indefiniteness.** `spawn` registers the recurring
  tick and `defer`s its teardown (the tick-lifecycle law above); each
  `receive<Tick>` dispatch is one bounded drain, run to completion.
- **The ONE grain of floor:** the kernel step — park → deliver due ticks →
  dispatch the head of the writer queue → park again — needs one unbounded
  back-edge CkLang deliberately cannot spell. That is an irreducible floor
  form at the `ck_syscall` tier (SANCTIONED, owner 2026-07-05: the ISA
  grows 22 → 23 at the kernel slice, deliberately, pinned). Everything the
  cycle repeats is CkLang.
- **Bootstrap spellings until their sugar slices land** (semantics
  identical, surface grows into the sketch): `Clock::tick(closure, ms)` =
  today's `Clock::register(clock, interval, mailbox, msg)` — the closure
  destructured into data; the lambda sugar is LC8's and desugars to
  `register`. `handle.destroy()` in a `defer` = `defer
  Clock::deregister(clock, t)` (landed, MA3b). `state { … }` = the arena's
  post-state region (the per-dispatch watermark law already assumes it).

Sequencing consequence (plan.md row 14c re-sliced, owner-confirmed):
receive LOWERING comes first (MA3c-1) so the tick→receive hookup is real
from day one; then the kernel + the Scheduler actor (MA3c-2); then `send`
lowering (MA3c-3).

### Landed at MA3c-2b (2026-07-05) — mechanism notes, semantics verbatim

The kernel + the cycle landed (`Scheduler.ck`, the `cycle` leaf — ISA
22 → 23 as sanctioned above; `tests/corpus/scheduler_tick` proves the tick
loop, the park, the per-dispatch reset, and drain-exit end to end). Two
MECHANISM notes where the implementation differs from a spelling recorded
here — the laws themselves are untouched:

- **The spawn-frame `defer` is not yet the sketch's spelling.** Today's
  `defer` is function-scoped, and the kernel runs AFTER the spawn body's
  frame closes — a `defer Clock::deregister(…)` inside `spawn` would stop
  the tick before the first park. The bootstrap spelling deregisters where
  the drain-exit condition wants it (the K-th dispatch's handler); the
  sketch's `spawn`-scoped `defer` lands with the **actor-frame defer**
  sugar slice (spawn's defers running at actor teardown). The no-orphan
  law holds meanwhile: a handler crash tears down the whole actor, and a
  clean exit is REACHED by the deregister.
- **The reset rides the kernel's dispatch tail, not a literal `defer`.**
  "Implementable AS the dispatch wrapper's `defer`" above is realized as
  `Scheduler.ck::dispatch_one`'s post-dispatch statements (peak fold, then
  cursor ← watermark), with the crash path breaking out BEFORE the rewind
  — the reset never masks the pending raise cell, and despawn's wholesale
  reclaim covers the crashed dispatch. The lifetime peak is folded into
  the kernel ctx and written back at exit (a real `defer` in
  `Scheduler::run`, both exits), so `ArenaHighWater` stays the measured
  per-conversation peak this section promises.

**With this, the scheduler model is fully decided; nothing in this file is
open.**
