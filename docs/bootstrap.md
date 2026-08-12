# Bootstrap — the app entry is a bare `fn main`

> **STALE below the one-line version (marked 2026-08-12). Read
> `tests/corpus/stdlib/Bootstrap.ck`'s own header first — it is the live
> contract.** This page was last revised 2026-07-07 and predates two rulings
> that moved the mechanism out from under it:
>
> - **The boot topology was inverted** (owner ruling, 2026-07-24). Bootstrap
>   starts the **Supervisor** as an ordinary actor through the same generated
>   lifecycle as every other, then tells it to spawn the app's entry actor via
>   the one spawn law `Spawn::spawn::<Main::Main>(sup)`. The shape this page
>   still describes — the first child birthing its own parent through a bespoke
>   registry-acquisition free fn, bracketed by begin/finish protocol calls — is
>   **deleted, and arch rule R9 (`r9_killed_supervisor_topology_stays_dead`)
>   keeps it dead.**
> - **There is no kernel cycle.** Every `Scheduler::cycle` / `Scheduler.ck`
>   reference below is dead: deleted at `4f918d37`, made permanent by the
>   2026-07-10 floor ruling. The recurrence is the OS timer behind the one
>   sanctioned non-1:1 grain, `Floor::tick`, registered **per actor**
>   ([decisions-scheduler-model.md](decisions/decisions-scheduler-model.md) —
>   which carries the full ledger).
>
> The one-line version immediately below is still correct. The boot *sequence*
> narrative that follows it is not, and is kept only as the record of what was
> superseded.

This is the contract for **how a CkLang program starts**. It sits between
[runtime.md](runtime.md) (the actor lowering taxonomy and the floor) and the
stdlib floor units (`Supervisor.ck`, `Mailbox.ck`, `Clock.ck`, `Tick.ck`,
`Meta.ck`, `Arena.ck`): it says what the compiler emits as *the* entry point,
and where the boot sequence lives.

The one-line version: **there is exactly one entry shape — a bare `fn main` —
and an actor app's entry is `Bootstrap.ck`'s `fn main`, which spawns the root
Supervisor actor and hands it the app's `Main` behavior to run. Because it is a
bare `fn main`, it is timed for free.**

---

## 0. What "runs in CkLang" means here — read this first

There is **no Rust in a compiled CkLang program.** Rust is the *compiler*: it
lexes, parses, resolves, builds the owned HIR, lowers to Floor IR, and drives
Cranelift. None of it survives into the binary. Everything that *runs* — the
boot sequence, the supervisor, the scheduler, every actor — is **CkLang**,
lowered HIR → Floor IR → Cranelift IR → x86-64 → a freestanding **Alpine** ELF.
Alpine is the only target.

The **only** irreducible floor is the raw OS syscall — `clock_gettime`,
`openat`, `write`, `nanosleep` — the hand-mapped intrinsic leaves in the floor
ISA. Nothing else is native. When this doc says a runtime component "is an
actor" or "installs the mailbox," it means CkLang code does it, lowered to
assembly like everything else.

There is one migration axis to keep straight, because it is *not* the Rust/CkLang
axis: today parts of the boot sequence are **hand-built as Floor IR by the driver
at compile time** (Rust calling `BodyBuilder`), instead of being written as
**CkLang source that flows through the normal front-end**. Both lower to identical
assembly — there is no runtime difference. The goal of this doc is to move the
boot path onto the second footing: real, parseable, greppable CkLang source in
`Bootstrap.ck`, not IR the compiler assembles by hand. That is the project's
**"stdlib is the only interface"** principle applied to startup.

---

## 1. One entry shape

Every compiled CkLang binary has one entry: a **bare `fn main`**. The compiler
adds exactly one thing to that entry and nothing else — an **execution-span
bracket**:

1. `clock_gettime(CLOCK_REALTIME)` at the very start of the instruction stream,
2. `clock_gettime` again at the end,
3. the difference (end − start), handed to the **reporter** as the app's total
   wall-clock runtime.

That bracket is the whole of the compiler's injected magic. Everything else the
program does — spawning the supervisor, spawning actors, doing work — is ordinary
CkLang the program (or the stdlib) spells out in source.

There are only two kinds of program, and they share this one entry:

| Program | Its bare `fn main` is… | Boots the actor runtime? |
|---|---|---|
| **Plain program** | the user's own `fn main` | no — just runs its body |
| **Actor app** | `Bootstrap.ck`'s `fn main` (stdlib source) | yes — root Supervisor + `Main` |

The compiler does not have a separate "actor entry" emit path. An actor app is a
bare `fn main` whose body happens to be the boot sequence — and that body is
CkLang source, not compiler-synthesized IR.

---

## 2. The actor topology — Supervisor and Scheduler are actors; Mailbox is the floor ring

The runtime is built from three components, and the split between them is a
**uniform rule**, not an accident of implementation:

| Component | Kind | Native (irreducible-floor) part |
|---|---|---|
| **Supervisor** | **actor** (the root actor) | none — its lifecycle ops are pass-desugared special forms, not floor |
| **Scheduler** | **actor** | `cycle` — the kernel back-edge, the one non-syscall floor grain |
| **Mailbox** | **floor ring** (not an actor) | none — a `Region`; every actor *has* one |

**The only irreducible floor is the raw syscall** (`clock_gettime`, `openat`,
`write`, `nanosleep`) **plus the single `Scheduler::cycle` back-edge** — the one
thing CkLang genuinely cannot express (the loop that re-enters dispatch),
[locked as "the ONE grain of floor" in decisions-scheduler-model.md](decisions/decisions-scheduler-model.md).
Everything else is ordinary CkLang.

**Supervisor is an actor.** It has its own arena and its own mailbox, and it runs
a receive loop over child lifecycle events (spawn / crash / exit) to apply
restart policy. This mirrors the pattern already stated in
[runtime.md](runtime.md): *the scheduler is an actor, the kernel cycle is floor.*
The supervisor's lifecycle operations — `dispatch` (a `CallIndirect` to the
behavior `FuncAddr`), `adopt`/`evict` (an arena-cell store), `raise_word` (a
cell load) — are **pass-desugared special forms over ordinary CkLang ops, not
floor**: none is a syscall, each is expressible in CkLang. Calling them "floor"
is the same muddle as the driver-synthesized entry — a classification to correct
(see §7).

**Mailbox is the floor ring, and cannot be an actor — that would be an infinite
regress.** An actor is *defined* by having a mailbox to receive through. If the
Mailbox were itself an actor, it would need a mailbox to receive through, which
is an actor with a mailbox, and so on without bottom. The mailbox is the
primitive the actor abstraction is built **on**, not something built out of it:
a bounded FIFO ring that every actor — the Supervisor and Scheduler actors
included — receives through. That is exactly why `Mailbox::install` returns a
`Region` (a header + ring, no behavior, no private arena, not scheduled). It is
floor.

### The root actor

`Supervisor::spawn()` spawns an actor — but who spawns the supervisor? Nothing
above it. It is the **root actor**, brought up by the boot `fn main` directly,
not scheduled by a parent. The design already carries this distinction:
`Meta.ck` emits **`spawned_root`** for the root and **`spawned`** for children.
So the two spawns are already first-class in the meta stream.

---

## 3. `Bootstrap.ck`

`Bootstrap.ck` is a **stdlib unit** (not yet written — this doc is its design).
Its `fn main` is the actor app's entry, and its body is short, because the actor
topology carries the weight:

```ck
fn main() {
  let supervisor = Supervisor::spawn()   // root actor  → Meta: spawned_root
  supervisor.run(Main)                    // spawn + supervise Main as a child,
                                          // drive the kernel cycle to quiescence,
                                          // then despawn  → Meta: spawned
}
```

Reading of the two lines:

- **`Supervisor::spawn()`** brings up the root Supervisor actor — allocates its
  arena, installs its mailbox (`Mailbox::install`, the floor ring), emits
  `spawned_root` over `Meta.ck` — and returns the supervisor handle.
- **`supervisor.run(Main)`** spawns `Main` as the supervised child (`spawned`),
  then drives the scheduler kernel cycle (`Scheduler::cycle`) under the
  supervisor's lifecycle until the system quiesces, then despawns. `run` is the
  whole-app lifecycle, which is exactly what the §1 timing bracket wraps.
  Under receiver-last binding this is `run(Main, supervisor)`; `Main` is the
  behavior special form (see §7 Q1) — the compiler settles it to the hoisted
  behavior's `FuncAddr`, because the surface cannot yet spell a function address
  (LC8 / closures pending).

Moving this sequence out of hand-built Floor IR and into `Bootstrap.ck` **source**
is the point: the boot path becomes real lowered CkLang that goes through the
same lexer → parser → resolve → HIR → Floor pipeline as any other unit, and the
eventual self-hosting swap changes only the compiler's implementation language,
never the layer boundary
([runtime.md §"Bootstrap reality vs. destination"](runtime.md)).

### Reconciling `Supervisor.ck`

`Supervisor.ck` today is written as a **protocol** — a flat `run(behavior: Int)`
plus `teardown`, driven by an entry the driver hand-synthesizes as Floor IR
(`Supervisor::run(FuncAddr(behavior))`). That protocol form, and the choice to
hand-build the entry in the driver rather than write it as CkLang source, is a
**drift to correct**, not the design. The Supervisor is an actor; reshaping
`Supervisor.ck` around the actor form (its own arena + mailbox + a receive loop
over child events, spawned via `Supervisor::spawn`) is part of landing this doc.

### Why a bare `fn main` — the free timing

Because `Bootstrap.ck`'s `fn main` **is** a bare `fn main`, it gets the §1
execution-span bracket automatically. The bracket wraps the *entire*
spawn → run → despawn lifecycle, so the reporter's runtime number is the **whole
app lifecycle** — with no special "actor timing" path in the compiler. The timing
falls out of the single entry shape.

This is why actors do **not** get their own injected timing: the *user's* `Main`
actor runs under the supervisor, and `Meta.ck` already stamps its
`spawned` / `MessageReceived` / `despawned` events with `Time::now()`. The
per-actor and per-message numbers come from the meta stream; the whole-app number
comes from `Bootstrap.ck`'s bare `fn main`. No number is measured twice, and none
is invented.

---

## 4. The timing scratch is arena-backed — no wild allocations

The execution-span bracket needs a little scratch memory: a `timespec` staging
area for `clock_gettime`, the stashed start-ns that must survive across the body,
and the buffer that frames the reported record. **That memory must come from the
arena** — accounted for and reclaimed like every other allocation — not from a
standalone static (`Linkage::Local` BSS) blob living outside the arena's budget.
"Bounded-everything" admits no unaccounted bytes, not even the compiler's own.

Consequences (all **decided**):

- A **timed bare `fn main` always installs an arena**, even if the user code
  allocates nothing — because the injected timing itself needs accounted memory.
- The timing block is a **fixed reservation** in the arena footprint — the same
  shape the actor state block uses for its `16 + 8·n` cursor reservation
  (`StateLayout::watermark()` in `compile/state.rs`): a value written by moving
  the cursor past it, not an `Arena::alloc` site. It is reclaimed on arena
  release.

> **Sizing note (accuracy).** The `16 + 8·n` watermark is computed in
> `compile/state.rs` (`StateLayout::watermark`), *not* `mem.rs`. `mem.rs`
> currently computes only the arena footprint and, per its own comment
> (`mem.rs:186-190`), does **not** yet price the reservation into the `--mem`
> report — a known undercount. Wiring the timing reservation (and the state
> reservation) into the `--mem` number is part of this slice.

### Proposed (Claude synthesis — not yet ratified)

- Address the timing block off the current-arena cell (`ck_arena_cell`, the
  stable region base) at a **reserved prefix offset** — `install` hands back a
  cursor already past the reservation. This gives the prologue and epilogue a
  stable known address with nothing to thread across the body, and keeps user
  `Arena::alloc` from colliding with it. (Alternative: make the timing block the
  first bump slot. The reserved-prefix form is preferred.)

---

## 5. What the compiler injects, precisely

On the bare-`fn main` entry only:

- **Prologue** (once, in the entry block, right after the arena install):
  `clock_gettime(CLOCK_REALTIME)` into the arena timing block, compose
  `sec * 1e9 + nsec` (the exact shape `Time::now` uses — **nanoseconds are the
  unit everywhere**), stash the start ns in the block.
- **Epilogue** (at each `Return`): capture the end ns the same way, compute the
  diff, and hand it to the reporter.

Every syscall involved is an existing freestanding leaf — `clock_gettime` is
already floor ISA (nr 228, promoted at MA3b), and the record write uses the
existing `openat`/`write`/`close` leaves. **No new ISA.** The bracket runs on the
bare-`fn main` entry and nowhere else; `Meta.ck` stays the sole emitter of actor
lifecycle events.

### How the number reaches the reporter

A **plain** `fn main` has no actor and no `Meta.ck` infrastructure to emit from —
so the whole-program execution span is the one event that legitimately lives
*below* the actor layer. The epilogue frames **one** minimal
`ProgramExecuted { start, end }` record from the **arena** timing block (§4) and
writes it with the raw `openat`/`write`/`close` floor leaves — the same channel
`Meta.ck` uses, but without requiring an actor.

The exact record shape and wire framing are a **small tracked item**, re-opened
here because the memory model changed (arena-backed, not static BSS). What is
**decided**: the scratch is arena-backed, the write is over the raw syscall
floor, and this event is distinct from `Meta.ck`'s actor lifecycle events.

---

## 6. Driver change (sketch)

The actor compile path
(`compile/supervisor.rs` / `compile/receive.rs` / `compile/state_probe.rs`)
stops **hand-synthesizing** a `ck_entry` Floor-IR body that calls
`Supervisor::run(FuncAddr(behavior))`. Instead the driver **compiles
`Bootstrap.ck`'s `fn main` from CkLang source** as the bare entry, and
`Bootstrap.ck` calls into `Supervisor` / `Scheduler` / `Mailbox` as ordinary
CkLang. The single `fn main` emit (`emit_fn_main_object_freestanding` in
`freestanding.rs`) already serves both the plain program and the actor app — it
just receives a normally-lowered `Bootstrap.ck::main` body instead of a
driver-built one.

---

## 7. Resolved design questions

These were open; the boot model above and existing precedents close them.

1. **How `Bootstrap.ck` names the app's `Main` behavior — RESOLVED.** A
   pass-desugared **behavior special form**: `Main` (as passed to
   `supervisor.run(Main)`) is settled by the driver to the hoisted behavior's
   `FuncAddr`. This is exactly the `Supervisor::dispatch` /
   `Alloc → Call(Arena::alloc)` precedent — a special form the lowering pass
   rewrites, with no codegen floor symbol (a call surviving to codegen is an
   honest error). The `FuncAddr` → pointer resolution already exists
   (`emit_func_addr`, LC7).

2. **`Supervisor` ↔ `Scheduler` composition — RESOLVED.** The Supervisor actor
   owns the lifecycle (spawn / adopt arena / despawn); `run` drives the Scheduler
   actor's kernel cycle (`Scheduler::cycle`) under that lifecycle until
   quiescence. Supervisor-outer, scheduler-inner, both actors — the same shape
   `runtime.md` already states for scheduler-as-actor-with-floor-cycle.

3. **How per-app sizing reaches `Bootstrap.ck` — RESOLVED.** As
   **compiler-settled constant arguments**, the `Mailbox::install(capacity,
   slot_width)` precedent: mailbox capacity, the clock table size, the scheduler
   watermark, and the arena footprint are settled by the driver and passed to the
   `Bootstrap.ck` / `Supervisor.ck` calls as constants. (Note: today `mem.rs`
   computes only the arena footprint, with mailbox stubbed to 0 — the per-app
   sizing of mailbox/clock/watermark is work this slice adds.)

4. **One static `Bootstrap.ck` vs. per-app generated — RESOLVED.** A **single
   static `Bootstrap.ck`**, parameterized by the behavior special form (Q1) and
   the settled constants (Q3) — the same way `Supervisor.ck` / `Mailbox.ck` are
   single static units parameterized by their intrinsics. No per-app generated
   entry.

### Remaining smaller items

- The exact `ProgramExecuted` record shape / wire framing (§5) — arena-backed and
  raw-syscall-written are decided; the byte layout is not yet pinned.
- The reserved-prefix vs first-bump-slot address for the timing block (§4
  Proposed).
- **Floor-ISA classification.** The intrinsic table currently counts
  `Supervisor::{dispatch,adopt,evict,raise_word}` and
  `Test::{arm,head,entries,disarm}` among the floor ISA, but these are pass-form
  desugarings (`CallIndirect` / arena-cell load-store), not native. Only the raw
  syscalls and the `Scheduler::cycle` back-edge are irreducible floor. Whether to
  reclassify the code taxonomy (and the floor count) or clarify the two tiers in
  the docs only is open.

---

## 8. Status

- **Design.** `Bootstrap.ck` is not yet written; the driver still hand-synthesizes
  the actor entry as Floor IR, and `Supervisor.ck` is still in its protocol
  (non-actor) form. Both are the drift this doc corrects.
- **`<Actor>::spawn()` front end landed (2026-07-07).** The parser recognizes
  `<TypePath>::spawn(args)` by the reserved `Spawn` token after `::` (a new
  `SpawnExpr` node), and it resolves + typechecks to `Actor<T>` for a declared
  `actor` — WITHOUT making `spawn` contextual (`spawn` stays a hard keyword; the
  earlier "make it contextual" question is CLOSED, it did not need to be).
  **Lowering is deferred** — a `spawn` reaching the pass is the honest
  `SpawnUnsupported` error. The uniform actor-instantiation lowering (`<Actor>::spawn()`
  runs, with the root `Supervisor` as one instance) is the next design/build phase.
- **Supersedes plan.md §4.** The earlier "bare `fn main` gets a COMPILER-INJECTED
  `ProgramExecuted` span" entry (commit `22e9fad`) was a **plan-level decision,
  never implemented in Rust** — there is no reverted code, only a stale decision.
  This doc supersedes it: the *idea* of a compiler-injected bare-`fn main` timing
  bracket survives, but the memory model is now arena-backed (§4) and the entry is
  unified under `Bootstrap.ck` source (§3). `plan.md` §4 should be updated to
  point here.

### Downstream doc updates (when this ratifies)

- `stdlib.md` — add `Bootstrap.ck` to the floor-unit list; note `Supervisor.ck`
  is an actor, `Mailbox.ck` is the floor ring.
- `plan.md` — supersede §4; add a scheduled row for the `Bootstrap.ck` boot-in-
  CkLang work and the `Supervisor.ck` actor reshape.
- `Supervisor.ck` / `decisions-scheduler-model.md` — reconcile the protocol form
  to the actor form.

## References

- [runtime.md](runtime.md) — the actor lowering taxonomy and the floor;
  scheduler-is-an-actor / kernel-cycle-is-floor.
- [actors.md](actors.md) — the actor model the app is written in.
- [decisions-scheduler-model.md](decisions/decisions-scheduler-model.md) — the kernel
  cycle, the per-dispatch arena reset, mailbox-full = raise.
- [docs/impl/memory-model/arenas.md](impl/memory-model/arenas.md) — arenas,
  capacity-reserved slots, the `16 + 8·n` reservation, no-GC wholesale reclaim.
- [stdlib.md](stdlib.md) — the floor units (`Supervisor.ck`, `Mailbox.ck`,
  `Scheduler.ck`, `Clock.ck`, `Time.ck`, `Arena.ck`, `Meta.ck`).
- [plan.md](../plan.md) — the ordering authority (runtime-first, one seam).
