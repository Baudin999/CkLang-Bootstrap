# Parked corpus apps

Actor-using corpus apps parked during the `plan_actor_state.md` re-architecture
(owner ruling, 2026-07-23). Revived one at a time once the new actor model
lands — see `plan_actor_state.md`.

An app leaves this directory when it checks clean AND runs. An app that stays
does so for a named, reproduced reason, recorded below so the next agent does
not re-derive it. A stale API call is never such a reason — that is a bug in
the app, and it gets fixed.

## Why two of the actor apps are still here (2026-08-11)

`dummy_supervisor` and `scheduler_tick` are **exploration stones for a runtime
that was replaced**, not apps with stale call sites. Neither is an edit away —
each needs a compiler or stdlib change. (`calc`, `route`, `snake`, `todo` and
`todo_effect` were not part of this pass.)

`spawn_pending` **left**: hole 1 below closed, and it is now
`corpus_test_run/spawn_births` — renamed on the `send_pending` → `send_lowers`
precedent, because the name pinned a compile-time failure that no longer exists.

### `dummy_supervisor` — a plain `fn main` supervising actors by hand

Its thesis is that spawning is two ordinary steps a supervisor performs:
allocate the actor's region, then run its `spawn` over that memory
(`Foo::Foo::spawn(region, id)`). The §2a/§5 model took both steps away from the
caller — `Actor::start::<M::A>()` acquires the region itself
(`Floor::mmap(sizeof::<A>())`) and the user `spawn` slot is
`ActorSpawn<T>::spawn(c)`, argument-less. What it needs:

- `Foo::Foo::spawn(mem, id)` — the three-segment `module::actor::slot` static
  call with user arguments. Today: `E0301 cannot find spawn in data type Foo`.
- `Mailbox::install::<Bar::Bar>()` and the `Mailbox<T>` newtype it returns —
  **deleted from the stdlib**; only `Mailbox::install_raw(capacity, width)`
  remains. Today: `E0301 cannot find install in module Mailbox`.
- the `state { }` block plus the `state.id` / `state with mut { … }`
  expression surface, all retired with the block (`ck_parser::actor_decl`).
- `receive<Int>` — a scalar has no ABI row, so it cannot be a message
  (`E0307`); a message type must be a record or a variant of a union that has
  a payload variant to give it a frame.

Verified working today: `Actor::start::<M::A>()` DOES run from a plain
`fn main` (the app's own `fn main` still wins as the entry). So the `fn main`
supervisor is not the blocker — the hand-driven spawn ABI and the deleted
mailbox surface are.

### `scheduler_tick` — the tick delivered through a kernel

Proved the model in `docs/decisions/decisions-scheduler-model.md` end to end,
then that implementation was deleted (`4f918d37`) — the doc's status header
now records both dates and what superseded it.

Its premise is a kernel that the compiler wires up: declare `mailbox: Region` +
`clock: Region` state fields and the compiler installs the ring and the timer
table, stores both handles into state BEFORE `spawn` runs, and enters
`Scheduler::run` after `spawn` returns. None of that exists:

- there is **no `Scheduler.ck`** in the stdlib, and no kernel-wiring convention
  on state fields — the §2a desugar appends exactly `id`, `sup` and `tick` to
  an actor's record and nothing else (`ckc sizes` prints the whole field list).
- the drive is per-actor, not a kernel loop (T13, owner decision D4): an actor
  with a receive set registers one `Floor::tick` in its own generated
  `ck_start` and drains its own mailboxes, and the one recurrence lives in the
  entry shell. There is no `Time::sleep` / `Clock::check_due` step for this app
  to hook, and no scheduler object to hand a clock to. Only a hand-written
  drive loop does that, which is `corpus/clock_tick`.
- `data Msg { Nop, Tick }` is all-bare, so it has no frame and no ABI row, and
  cannot be a message type (`E0307`).

Rewriting it to install its own clock and drive its own loop inside `spawn`
would make it `clock_tick` hosted in an actor — a different app, and one the
corpus already has. It stays parked until the scheduler lands.

## The two runtime holes found while reviving the others — both CLOSED (2026-08-11)

Kept as the record of what the parking was hiding; each now has a gate, so
neither can come back silently.

1. **A receive-less actor cannot be started.** The deleted root pump emitted
   `M::ck_drain(c.sup, h.id)` for every `let h = Actor::start::<M::A>()`, but
   `emit_runtime_fns` generated `ck_drain` only for an actor WITH receives, so
   starting a slot-less actor was `E0301 cannot find ck_drain in module M`.
   **Closed** by emitting the drain unconditionally: a receive-less actor has no
   mailbox, so its drain is the empty one, and it says so. The pump's caller
   could not have made that decision — it was built page-locally and the target
   is another page. (The pump itself is gone as of T13; the unconditional drain
   stays, because a module's published surface should not depend on who is
   asking.) Gated by `corpus_test_run/spawn_births`, which is `spawn_pending`
   revived.
   Still open, separately: dropping the `let` to dodge the pump moves the
   failure to codegen — `Actor::start::<…>()` in *statement* position is an
   "unsupported Floor IR form". Reproduced again at this commit; nothing pins it
   yet.
2. **A child that `stop()`s inside its own `spawn` SIGSEGVs.** Stopping from a
   `receive` handler was fine (that is what `send_lowers` and `counter_inc` do);
   stopping during the birth released the region while the starter still held
   it. **Closed** at `67760b30` by minting and registering the id BEFORE the
   user `spawn` runs, so the only word `ck_start` touches afterwards lives in
   the caller's frame. Gated by `tests/capability/stop_inside_spawn.cktest`.
