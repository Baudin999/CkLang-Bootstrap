# Bootstrap — the app entry is a bare `fn main`

This is the contract for **how a CkLang program starts**. It sits between
[runtime.md](runtime.md) (what runs the actor model) and the stdlib floor
(`Supervisor.ck`, `Mailbox.ck`, `Scheduler.ck`, `Meta.ck`, `Arena.ck`): it says
what the compiler emits as *the* entry point, and where the boot sequence lives.

The one-line version: **there is exactly one entry shape — a bare `fn main` —
and an actor app's entry is `Bootstrap.ck`'s `fn main`, which starts the mailbox,
starts the supervisor, and spawns the app's `Main` actor. Because it is a bare
`fn main`, it is timed for free.**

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
program does — booting a runtime, spawning actors, doing work — is ordinary
CkLang the program (or the stdlib) spells out.

There are only two kinds of program, and they share this one entry:

| Program | Its bare `fn main` is… | Boots a runtime? |
|---|---|---|
| **Plain program** | the user's own `fn main` | no — just runs its body |
| **Actor app** | `Bootstrap.ck`'s `fn main` (stdlib) | yes — mailbox + supervisor + `Main` |

The compiler does not have a separate "actor entry" emit path. An actor app is a
bare `fn main` whose body happens to be the boot sequence.

---

## 2. `Bootstrap.ck`

`Bootstrap.ck` is a **stdlib unit** (not yet written — this doc is its design).
Its `fn main` is the actor app's entry, and its body does what the driver used to
synthesize in Rust (`compile/supervisor.rs`: `ck_entry → Supervisor::run`):

- **install the mailbox** — the bounded FIFO ring (`Mailbox::install`),
- **start the supervisor** — the single-actor lifecycle protocol
  (`Supervisor.ck`: spawn → adopt arena → run → despawn, with the lifecycle +
  arena meta events over `Meta.ck`),
- **spawn the `Main` actor** — `Main::spawn()`, exactly as any other actor is
  spawned; its behavior runs under the scheduler kernel cycle (`Scheduler.ck`).

Moving this sequence out of Rust and into `Bootstrap.ck` is the project's
**"stdlib is the only interface"** principle applied to startup: the boot path
becomes real lowered CkLang, and the eventual self-hosting swap changes only the
implementation language, never the layer boundary
([runtime.md §"Bootstrap reality vs. destination"](runtime.md)).

### Why a bare `fn main` — the free timing

Because `Bootstrap.ck`'s `fn main` **is** a bare `fn main`, it gets the §1
execution-span bracket automatically. The bracket wraps the *entire* boot →
run → teardown sequence, so the reporter's runtime number is the **whole app
lifecycle** — with no special "actor timing" path in the compiler. The timing
falls out of the single entry shape.

This is why actors do **not** get their own injected timing: the *user's* `Main`
actor runs inside the supervisor lifecycle, and `Meta.ck` already stamps its
`ActorSpawned` / `MessageReceived` / `ActorDespawned` events with `Time::now()`.
The per-actor and per-message numbers come from the meta stream; the whole-app
number comes from `Bootstrap.ck`'s bare `fn main`. No number is measured twice,
and none is invented.

---

## 3. The timing scratch is arena-backed — no wild allocations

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
  shape `mem.rs` already uses for the actor state block's `16 + 8·n` cursor
  reservation, which is counted into the arena size without being an
  `Arena::alloc` site. It therefore shows up in the `--mem` report and is
  reclaimed on arena release.

### Proposed (Claude synthesis — not yet ratified)

- Address the timing block off the current-arena cell (`ck_arena_cell`, the
  stable region base) at a **reserved prefix offset** — `install` hands back a
  cursor already past the reservation. This gives the prologue and epilogue a
  stable known address with nothing to thread across the body, and keeps user
  `Arena::alloc` from colliding with it. (Alternative: make the timing block the
  first bump slot. The reserved-prefix form is preferred.)

---

## 4. What the compiler injects, precisely

On the bare-`fn main` entry only:

- **Prologue** (once, in the entry block, right after the FS5 arena install):
  `clock_gettime(CLOCK_REALTIME)` into the arena timing block, compose
  `sec * 1e9 + nsec` (the exact shape `Time::now` uses — **nanoseconds are the
  unit everywhere**), stash the start ns in the block.
- **Epilogue** (at each `Return`): capture the end ns the same way, compute the
  diff, and hand it to the reporter.

Every syscall involved is an existing freestanding leaf (`clock_gettime` is
already floor ISA, promoted at MA3b) — **no new ISA**. The bracket runs on the
bare-`fn main` entry and nowhere else; `Meta.ck` stays the sole emitter of actor
lifecycle events.

> **Note.** How the runtime number reaches the reporter (a `Meta.ck`
> `ProgramExecuted` record on the meta stream, versus a more direct channel) is a
> **wire/reporter decision, tracked separately**. The prior implementation that
> wrote a compiler-framed `ProgramExecuted` record from a static BSS blob was
> **reverted** in favor of this arena-backed design; the record shape is re-opened
> along with §3.

---

## 5. Driver change (sketch)

The actor compile path
(`compile/supervisor.rs` / `compile/receive.rs` / `compile/state_probe.rs`)
stops synthesizing a `ck_entry` that calls `Supervisor::run` in Rust. Instead the
driver **compiles `Bootstrap.ck`'s `fn main` as the bare entry**, and
`Bootstrap.ck` calls into `Supervisor` / `Scheduler` / `Mailbox` as ordinary
CkLang. The single `fn main` emit (`freestanding.rs`) then serves both the plain
program and the actor app.

---

## 6. Open questions (need decisions before implementation)

1. **How `Bootstrap.ck` names the app's `Main` behavior.** The surface cannot yet
   spell a function address (LC8 / closures pending), so `Main::spawn()` cannot be
   literal pure CkLang today. *Proposed:* a pass-desugared `Main::spawn()`
   **special form** the driver settles to the hoisted behavior's `FuncAddr` — the
   `Supervisor::dispatch` / `Arena::alloc` `= intrinsic` precedent. Needs
   ratification, or a different mechanism.
2. **`Supervisor::run` ↔ `Scheduler::run` composition.** How the supervisor
   lifecycle and the kernel cycle compose inside `Bootstrap.ck`'s `fn main` (order,
   who installs which region, how the ctx is packed) must be pinned against the
   current entry before the body is written.
3. **How per-app sizing reaches `Bootstrap.ck`.** Mailbox capacity, clock table,
   the scheduler watermark, and the arena footprint are computed per app by
   `mem.rs`. Does `Bootstrap.ck` receive these as compiler-settled constants
   (the `Supervisor::run(behavior: Int)` precedent), and how?
4. **One static `Bootstrap.ck` vs. per-app generated.** Is there a single stdlib
   `Bootstrap.ck` parameterized by intrinsics/settled constants, or does the
   driver generate a thin per-app `fn main` that calls shared `Bootstrap` helpers?

---

## 7. Status

- **Design only.** `Bootstrap.ck` is not yet written; the driver still synthesizes
  the actor entry in Rust.
- The prior **compiler-injected `ProgramExecuted` span** implementation (an
  approach that framed the record from a static BSS scratch on the bare-`fn main`
  path) was **reverted**; this doc is the replacement design. The *idea* of a
  compiler-injected bare-`fn main` timing bracket survives — the memory model
  (arena-backed) and the framing (unified under `Bootstrap.ck`) are what changed.

## References

- [runtime.md](runtime.md) — the actor lowering taxonomy and the floor.
- [actors.md](actors.md) — the actor model the app is written in.
- [decisions-scheduler-model.md](../decisions-scheduler-model.md) — the kernel
  cycle, the per-dispatch arena reset, mailbox-full = raise.
- [docs/impl/memory-model/arenas.md](impl/memory-model/arenas.md) — arenas,
  capacity-reserved slots, no-GC wholesale reclaim.
- [stdlib.md](../stdlib.md) — the floor units (`Supervisor.ck`, `Mailbox.ck`,
  `Scheduler.ck`, `Clock.ck`, `Time.ck`, `Arena.ck`, `Meta.ck`).
- [plan.md](../plan.md) — the ordering authority (runtime-first, one seam).
