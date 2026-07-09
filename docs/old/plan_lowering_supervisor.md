# plan_lowering_supervisor.md — Supervisor as an actor + `Bootstrap.ck` source

Work item **#1** (see [plan.md](plan.md), work order). Everything here runs as
CkLang lowered to a freestanding Alpine ELF; the only native seam is the raw
syscall — Rust is only the compiler.

## Goal

Retire the last two pieces of boot drift the design already condemns
([docs/bootstrap.md](docs/bootstrap.md) §§2–3, §8):

1. `Supervisor.ck` is a flat `run(behavior: Int)` **protocol** → reshape into an
   **actor** (the root actor: its own arena + mailbox + a receive loop over child
   lifecycle events, spawned via `Supervisor::spawn()`).
2. The actor entry is **driver-hand-synthesized Floor IR**
   (`compile/supervisor.rs::entry_body` → `Supervisor::run(FuncAddr(behavior))`) →
   replace with **`Bootstrap.ck` source**:
   `fn main { let s = Supervisor::spawn(); s.run(Main) }`.

## Steps

1. **`Bootstrap.ck` stdlib unit** — write `fn main` = `Supervisor::spawn()` +
   `supervisor.run(Main)`. `Main` is the behavior special form (the driver settles
   it to the hoisted behavior's `FuncAddr` — the `Supervisor::dispatch` /
   `Alloc → Call(Arena::alloc)` precedent). One static unit, parameterized by
   settled constants (bootstrap.md §7 Q1/Q3/Q4).
2. **`Supervisor::spawn()` + the actor form** — the root actor gets its own arena +
   mailbox (`Mailbox::install`) and emits `Meta::spawned_root`. `run(Main)` spawns
   the child (`Meta::spawned`), drives `Scheduler::cycle` under the lifecycle to
   quiescence, then despawns. Folds the current `fn run` / `teardown` procedure
   (docs/stdlib.md FS7a/FS7b rows) into the actor.
3. **Driver: stop hand-synthesizing the entry** — `compile/supervisor.rs` compiles
   `Bootstrap.ck::main` through the normal front-end instead of building
   `entry_body` IR; the single `emit_fn_main_object_freestanding` serves it.
4. **Arena-backed execution-span bracket** (bootstrap.md §§4–5) — the injected
   `clock_gettime` t0/t1 on the bare `fn main`, scratch from the **arena** (not a
   static BSS blob), `ProgramExecuted` written via raw `openat`/`write`/`close`.
5. **Floor-ISA reclassification** (bootstrap.md §7) — `Supervisor::{dispatch,
   adopt, evict, raise_word}` + `Test::*` are pass-form desugarings, not true
   floor (only the syscalls + `Scheduler::cycle` are). Decide: recount the ISA
   table or keep the docs-only two-tier note (both are currently tagged
   `NOT CORRECT` in `src/rust/crates/ck_driver/tests/floor_isa.rs`).

## Downstream doc updates (bootstrap.md §8)

- [docs/stdlib.md](docs/stdlib.md) — add `Bootstrap.ck`; note `Supervisor` is an actor.
- [plan.md](plan.md) — supersede §4 (done); add the row for this work.
- [docs/decisions/decisions-scheduler-model.md](docs/decisions/decisions-scheduler-model.md)
  — reconcile the protocol→actor form.

## Gate / done-when

An actor app boots through `Bootstrap.ck` **source** (no `entry_body` IR); the
`Supervisor` is a real actor (root spawn = `spawned_root`); every existing
`RUNTIME_TESTED` actor gate (`freestanding_actor`, `scheduler_tick`, `helloWorld`,
`greeter`) stays green with a shape-identical meta stream.

## Sources

[docs/bootstrap.md](docs/bootstrap.md) §§2–8 · [docs/stdlib.md](docs/stdlib.md)
FS7a/FS7b rows · [docs/decisions/decisions-scheduler-model.md](docs/decisions/decisions-scheduler-model.md).
