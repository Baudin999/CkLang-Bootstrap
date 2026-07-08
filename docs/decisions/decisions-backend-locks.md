# decisions-backend-locks.md — the backend locked decisions

**Status:** consolidated 2026-07-08. This is the canonical, single-artifact
record of the **backend** (runtime / lowering / codegen / floor) locked
decisions. It gathers decisions previously spread across the sibling
`decisions-*.md` files, [`README.md`](../../README.md), [`plan.md`](../../plan.md),
and [`docs/`](../README.md); each row points to the canonical source that states
it in full.

This file is a **record of decisions**, not a plan. It states what is locked and
where it is documented — nothing about any in-flight work.

Scope: backend only. Front-end locks (parse / resolve / typecheck) are recorded
in their own docs and listed under §"Front-end locks (recorded elsewhere)" for
boundary clarity.

---

## The backend locks

| # | Lock | The decision | Canonical source |
|---|---|---|---|
| B1 | **Freestanding syscall floor** | The compiled binary is a freestanding static ELF (`-nostdlib -static`), booted by a hand-asm `_start` + `ck_syscall`. The only native leaves are the raw OS syscalls (per-OS `intrinsic → SyscallSpec`) and the `Memory` machine-ops. | [stdlib.md](../stdlib.md) |
| B2 | **No runtime Rust footprint** | Rust is the compiler only. No Rust runs in the produced binary; every piece of runtime logic is CkLang. | [README.md](../../README.md), [lowering.md](../lowering.md) |
| B3 | **Cranelift = mechanical emit only** | Codegen reads Floor-core primitives and emits ~1:1 machine ops; it invents no libcalls. The freestanding link gate (`nm -u` empty) enforces it. | [lowering.md](../lowering.md), [plan.md](../../plan.md) |
| B4 | **Plural lowerings** | One semantics may have several lowerings (the actor tiers). The correctness contract between them is the meta-stream diff, not matching an interpreter. | [lowering.md](../lowering.md), [plan.md](../../plan.md) |
| B5 | **Two-substrate runtime** | A program emits two substrates — the program itself and an observable meta stream (a file in a bind-mount). The meta stream is a first-class output. | [meta-substrate.md](../meta-substrate.md), [README.md](../../README.md) |
| B6 | **No-GC actor-local arenas** | No garbage collector. Memory is actor-local arenas with ownership-transfer on send. Load-bearing for replay / time-travel. | [impl/memory-model](../impl/memory-model/README.md) |
| B7 | **Per-dispatch arena reset** | At the end of each dispatch the arena cursor rewinds to the post-state watermark (state below, transients above). Awaited conversations defer the reset. | [decisions-scheduler-model.md](decisions-scheduler-model.md) |
| B8 | **Scheduler model** | Cooperative scheduling; a single FIFO writer queue per state; run-to-completion dispatch; deterministic ordering. A full mailbox raises (no backpressure). | [decisions-scheduler-model.md](decisions-scheduler-model.md) |
| B9 | **Supervisor / Scheduler are actors** | The Supervisor (root) and the Scheduler are ordinary CkLang actors; the Mailbox is a floor ring. Boot is actor spawn, not a protocol or compiler-built boot IR. | [bootstrap.md](../bootstrap.md), [decisions-scheduler-model.md](decisions-scheduler-model.md) |
| B10 | **Bounded-everything; one unbounded edge** | Every surface loop and recursion declares a static bound. The sole deliberately-unbounded control-flow edge in the system is the scheduler park cycle. | [plan.md](../../plan.md), [decisions-scheduler-model.md](decisions-scheduler-model.md) |
| B11 | **trap-not-catch / four failure modes** | The handler keyword is `trap`. An uncaught raise crashes the actor — a valid outcome the supervisor records. Errors RETURN up the call chain; a raise BREAKS the stack (the raise-cell error-return transform). | [decisions-error-and-type-model.md](decisions-error-and-type-model.md) |
| B12 | **Assert = non-fatal meta observation** | An assert is a non-fatal observation: it emits an `AssertEvaluated` meta event and continues. Narrowing uses `Assert::guard`. | [decisions-assert-model.md](decisions-assert-model.md) |
| B13 | **Buffers / explicit String-build** | Mutable building is explicit via `Buffer<T>` / `StringBuf`; `freeze` consumes to an immutable value. No as-if optimizer; `+` is one-shot. | [impl/memory-model](../impl/memory-model/README.md) |
| B14 | **Send is serialize** | Cross-actor send is serialize → transmit → deserialize. Only `imm` values plus tags / ActorIds cross the boundary. Zero-copy for co-located actors is a later optimization, not the model. | [actors.md](../actors.md) |
| B15 | **Loop arena sizing** | Loop allocations are priced by their declared bound (×N). Slot-reuse escape analysis is deferred. | [lowering.md](../lowering.md), [impl/memory-model](../impl/memory-model/README.md) |
| B16 | **The actor is the ONLY mutable persistent state** | Mutable, persistent state exists in exactly one form in the whole language: an actor's `state { }`. Modules NEVER carry state. There are no statics, no module globals, no ambient cells. See the spotlight below — this is load-bearing and total. | [actors.md](../actors.md), §"B16 spotlight" below |

---

## B16 spotlight — the actor is the only mutable persistent state

**Locked by owner, 2026-07-08. This is total, and it is stated as a positive
invariant of CkLang — not as a workaround for a C/Rust problem.**

> **Mutable, persistent state exists in exactly one form: an actor's
> `state { }`.** It is `uniq`, private, and race-free by the actor-isolation
> boundary (one receive touches it at a time), and it is mutated only with
> `with mut`. That is the sole construct for persistent mutable state in the
> entire language.

The complete carve-up of state, with no fourth category:

- **Actor `state { }`** — the *only* mutable persistent state. Private to the
  actor; the outside world reaches it only by sending a message.
- **Frame-local mutation** — `let mut`, `Buffer<T>` / `StringBuf`: `uniq` but
  **transient**, living in the frame and reclaimed at frame/dispatch end. Not
  persistent.
- **Everything else is `imm`** — module-level bindings, records, `data`: pure,
  copied with `with`, never mutated in place.

**Modules are pure. A module NEVER carries state.** A `mod` is functions plus
immutable data; it has no persistent mutable storage of any kind. If a subsystem
needs persistent mutable state, it is an **actor** — that is what actors are for.
`Test` and `Supervisor` are actors (B9) precisely because they hold state.

**What this forbids — the C/Rust patterns that do NOT exist in CkLang:**

- no `static` / global mutable variable;
- no module-level mutable global or "module singleton";
- no thread-local;
- no ambient "current context" object threaded through call chains as a
  language obligation;
- no compiler-owned mutable cell exposed as a *language concept*. The runtime
  "cells" (the arena / test / raise cells) are **not** a language feature — they
  are the compiler's lowering of **actor `state`** for the single-actor
  bootstrap interim, and each is deleted and re-expressed as ordinary
  `state { }` fields on its owning actor (`plan_floor_drift.md` D4/D5,
  `plan_lowering_supervisor.md`).

**The one irreducible seam (mechanism, not a language global):** an actor's
`state` lives in its state-region, reached from a single anchor — *the current
actor* — which the scheduler installs on dispatch and the bootstrap establishes
for the root actor (B9, [bootstrap.md](../bootstrap.md)). Every actor's `state`,
its arena, and its raise slot hang off that one anchor at static offsets. This
anchor is the model's "stack pointer": it is compiler/scheduler mechanism, it is
singular, and it is **not** a mutable global the surface language can or should
name. CkLang source names `state`; it never names the anchor.

**Consequence for the floor-drift cascade:** the `arm`/`head`/`entries`/`disarm`
and `adopt`/`evict`/`raise_word` intrinsics are per-actor `state` reads/writes
that only the compiler can name today. They are drift: once `Test` / `Supervisor`
carry their state as actors, those ops become ordinary `with mut` / bare-name
field access, lowered by the shipped actor-`state` law (`state_lower`, MA3c-2a) —
zero intrinsics, zero new mechanism. B1/B2 (D4/D5) are therefore **downstream of
the actor reshape**, not precursors to it.

---

## Front-end locks (recorded elsewhere)

Listed for boundary clarity only — these govern parse / resolve / typecheck and
are documented in their own subjects, not here:

synthesis-only inference · the type model (records + or-unions, no subtyping,
invariant generics) and its framing · the five-keyword carve-up
(`type/newtype/record/data/trait`) · type-vs-value operators · no
Exception family · the module system · N3 shadowing / the style-lint layer ·
the `seed` keyword · inherent impls + receiver binding · manifest typing ·
the error pipeline (diagnostics) · the effect-row model ·
provider-binding-via-config · the mutation model (surface `with` / `with mut`).

---

## Unresolved classifications (pending owner)

Two locks sit on the backend/front-end boundary and are not yet filed:

1. **The mutation model** is a front-end surface concern (`with` / `with mut`),
   but its clause "`newtype` only for irreducible floor" touches the floor
   boundary — is that clause a backend lock (B-list) or not?
2. **Provider-binding-via-config** is a resolve-time concern, but the effect →
   provider dispatch it drives is codegen (`ck_driver/compile/dispatch.rs`) — is
   the dispatch mechanism a backend lock?

## Sources

[decisions-scheduler-model.md](decisions-scheduler-model.md) ·
[decisions-error-and-type-model.md](decisions-error-and-type-model.md) ·
[decisions-assert-model.md](decisions-assert-model.md) ·
[README.md](../../README.md) · [plan.md](../../plan.md) ·
[stdlib.md](../stdlib.md) · [bootstrap.md](../bootstrap.md) ·
[lowering.md](../lowering.md) · [meta-substrate.md](../meta-substrate.md) ·
[actors.md](../actors.md) · [impl/memory-model](../impl/memory-model/README.md).
