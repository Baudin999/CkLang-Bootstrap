# Parked corpus apps

Actor-using corpus apps parked during the `plan_actor_state.md` re-architecture
(owner ruling, 2026-07-23). Revived one at a time once the new actor model
lands — see `plan_actor_state.md`.

An app leaves this directory when it checks clean AND runs. An app that stays
does so for a named, reproduced reason, recorded below so the next agent does
not re-derive it. A stale API call is never such a reason — that is a bug in
the app, and it gets fixed.

## Why three of the actor apps are still here (2026-08-11)

`dummy_supervisor` and `scheduler_tick` are **exploration stones for a runtime
that was replaced**, not apps with stale call sites; `spawn_pending` is blocked
on a runtime hole (below). None of the three is an edit away — each needs a
compiler or stdlib change. (`calc`, `route`, `snake`, `todo` and `todo_effect`
were not part of this pass.)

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
  on state fields — the §2a desugar appends exactly `id` and `sup` to an
  actor's record and nothing else (`ckc sizes` prints the whole field list).
- the generated root pump (`ck_load::desugar::lifecycle::build_pump`) is a bare
  registry drain — `while<1024> Supervisor::live(c.sup) > 0 { M::ck_drain(…) }`
  — with no `Time::sleep` / `Clock::check_due` step, so a registered tick is
  never made due and never enqueued. Only a hand-written drive loop does that,
  which is `corpus/clock_tick`.
- `data Msg { Nop, Tick }` is all-bare, so it has no frame and no ABI row, and
  cannot be a message type (`E0307`).

Rewriting it to install its own clock and drive its own loop inside `spawn`
would make it `clock_tick` hosted in an actor — a different app, and one the
corpus already has. It stays parked until the scheduler lands.

### `spawn_pending` — the birth alone, with nothing sent

Its sibling `send_pending` graduated (it is `corpus/send_lowers` now: a real
`Actor::start` + a real `send`). This one cannot, because the app it graduates
into is a birth with NO message — and a childless-of-messages actor is exactly
what today's runtime cannot start. Its own stale points (two actors in one
file; the `<Actor>::spawn()` spelling, which is now `Actor::start::<M::A>()`)
are ordinary edits; the blocker is hole 1 below. When that closes, `Widget`
gets its own module page and this becomes the birth-only stone it promised.

## Two runtime holes found while reviving the others (2026-08-11)

Both reproduced standalone; neither has a corpus app pinning it yet.

1. **A receive-less actor cannot be started.** `build_pump` emits
   `M::ck_drain(c.sup, h.id)` for every `let h = Actor::start::<M::A>()`, but
   `emit_runtime_fns` generates `ck_drain` only for an actor WITH receives, so
   starting a slot-less actor is `E0301 cannot find ck_drain in module M`.
   Dropping the `let` to dodge the pump moves the failure to codegen:
   `Actor::start::<…>()` in statement position is an "unsupported Floor IR
   form". Either the pump skips targets with no receives, or `ck_drain` is
   emitted unconditionally.
2. **A child that `stop()`s inside its own `spawn` SIGSEGVs.** Stopping from a
   `receive` handler is fine (that is what `send_lowers` and `counter_inc` do);
   stopping during the birth releases the region while the starter still holds
   it. Reproduced under both an `actor Main` root (via the pump) and a plain
   `fn main`.
