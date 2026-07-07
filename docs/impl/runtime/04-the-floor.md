# 04 — The floor: compiled actor lifecycle (landed mechanics)

> **⚠ SUPERSEDED IN PART (post-FS8) — CANDIDATE FOR REMOVAL.** Written in the `ck_rt` era. `ck_rt` (the Rust runtime library) was **deleted at FS8**: there is **zero Rust in the binary** — the floor is CkLang stdlib units (`Supervisor.ck`, `Meta.ck`, `Arena.ck`, …) lowered to a freestanding Alpine ELF, and **Rust is only the compiler**. The **Supervisor is the root actor** (not a `run` protocol/mechanism), the **Mailbox is the floor ring**, and the boot entry belongs in `Bootstrap.ck` **source** (a driver-hand-synthesized Floor-IR entry is drift). Read any "the floor library is `ck_rt`", "links against `ck_rt`", or `ck_rt_*`-as-live-floor below as the CkLang floor over raw syscalls (host-side wire decoding now lives in `ck_wire`). **This doc records exactly the driver-hand-synthesized Floor-IR entry (`ck_rt_run_actor`, `libck_rt.a`, the synthesized actor `main`) that [bootstrap.md](../../bootstrap.md) §§3,6 flags as drift to migrate into `Bootstrap.ck` source — it is retained only as a cross-reference target, not as the current mechanism.** Current model: [runtime.md](../../runtime.md) §"Bootstrap reality vs. destination" and [bootstrap.md](../../bootstrap.md).

The as-built record for order **5a** of [substrate-and-supervisor.md](substrate-and-supervisor.md).
After 5a, a compiled `actor` binary boots a root supervisor, spawns its declared
actor as an `Ephemeral` child with a trivial behavior, and emits the actor
lifecycle to the meta-stream file the host streams back ([03-meta-wire.md](03-meta-wire.md)).
This doc records *what shipped* in 5a; **5b** appends arena-reclaim accounting,
the `RuntimeState` flush, and the two-actor fixture (it is not covered here).

## What 5a lands

`ckc run` on a single file that declares `actor Main` (and **no** `fn main`)
produces a binary whose synthesized entry, at boot, emits exactly:

```
ActorSpawned  { actor: 0, kind: "RootSupervisor", parent: None }
ActorSpawned  { actor: 1, kind: "Main",           parent: Some(0) }
ActorDespawned { actor: 1, reason: Normal }
```

then exits `0`. At 5a the `spawn` behavior is trivial (empty). A **later slice**
(recorded in [Actor behavior execution](#actor-behavior-execution) below) makes a
non-empty `spawn` body run as compiled code *between* the `Main`-spawned and
`Main`-despawned events — so the lifecycle is unchanged but the body's effects
(e.g. an `StdoutLog::info` write) land during the actor's life.

## The four pieces

### 1. The floor run-actor entry — `ck_rt::entry::ck_rt_run_actor`

A new C-ABI export beside the F2/F4 entries (`ck_rt_exit_code`, `ck_rt_boot`). At
5a it took just the name `(ptr, len)`; the later behavior-execution slice grew a
third nullable behavior fn-pointer argument (see
[Actor behavior execution](#actor-behavior-execution)):

```rust
pub extern "C" fn ck_rt_run_actor(name_ptr: *const u8, name_len: usize) -> i32
```

It materializes the actor's `kind` name from the `(ptr, len)` the backend passes,
emits each event of the lifecycle sequence through F4's `emit_meta_event` (the
**file** wire, `/work/meta.stream`), and returns `0`. It is the order-5a body of
"boot the supervisor, spawn `Main`, run to completion, return its status" — the
entry the [F2 entry-shape doc](../lowering/01-cranelift-emit.md) anticipated the
boot path would grow into.

The lifecycle sequence is **not** hand-written inside the entry. It comes from
`ck_rt::single_actor_lifecycle(name) -> [MetaEvent; 3]` — the single source of
truth for the order, identities (root `0`, child `1`), kinds, and despawn
reason. The in-memory `Runtime` (the host-side model that `ck_cktest` and
`app::run_actor` drive) reproduces the identical sequence through its own
`MetaStream`; a `ck_rt` unit test asserts the two agree, so the two emit sinks
(file wire vs in-memory stream) can never drift. The compiled path emits through
`emit_meta_event` to the file — it does **not** route through the in-memory
`Runtime`, which stays untouched (single execution path: the binary is the
engine).

### 2. The synthesized actor `main` — `ck_codegen::emit_actor_object`

A second codegen entry alongside `emit_object` (the literal/arith `fn main`
path, untouched). It emits a process `main` (C ABI, returns `i32`) that:

- embeds the actor name as a private, read-only **data symbol**
  (`Linkage::Local`), and
- calls the imported `ck_rt_run_actor` with `(symbol address, name length)`,
  returning that call's `i32` as the process exit status.

`ck_rt_run_actor` is an imported symbol resolved at link time against
`libck_rt.a`, exactly like `ck_rt_exit_code`. No Floor IR is walked: 5a lowers
no user body.

### 3. The compile-path branch — `ck_driver::compile`

`compile_main_object` runs the full front-end + type-check cascade as before;
once the file is clean it checks for an `actor` declaration (`first_actor_name`,
the `DeclHead::Actor` lookup mirroring `app::lookup_actor`). If the module
declares an actor, it emits the actor object via `emit_actor_object` with that
actor's name; otherwise it falls through to the existing `fn main` path. Single
file only at 5a (no stdlib closure) — the gating actor has no effects, so it
resolves clean single-file.

### 4. The lifecycle on the file wire

Nothing new in the wire codec: the three events are the existing
`MetaEvent::ActorSpawned` / `ActorDespawned` variants, framed by `ck_rt::wire`
and read back by the host `StreamReader` ([03-meta-wire.md](03-meta-wire.md)).
The `ckc run` container exec already sets `CK_META_STREAM=/work/meta.stream`, so
the events land in the bind-mount and the host reads them through the same mount.

## The F4 stub boot emit

F4's `ck_rt_boot` emitted one stub `TestStarted` to prove the channel was alive.
At 5a that stub stays the boot path for a literal **`fn main`** binary (so F2's
`42`/`9` codegen goldens and F4's `meta_first_event` streaming proof stay green),
but an **actor** binary no longer calls it — its entry calls `ck_rt_run_actor`,
which emits the real lifecycle instead. The two binary shapes have two entries;
neither regresses the other.

## Gating fixture

`crates/ck_driver/tests/actor_lifecycle.rs` (`actor_lifecycle`) runs the real
`ckc --container <name> run Main.ck` on `actor Main { spawn() {} test {} }` (the
`noop` corpus shape — the smallest actor that resolves clean single-file),
compiles it through the actor-entry path, runs it in Alpine, and reads
`/work/meta.stream` back through the mount. It asserts the three events, their
kinds, the `Main → root` parent linkage, and the order. Parallel-safe (unique
container name) and leak-free (`Drop` guard `docker rm -f`), mirroring the
F3/F4 fixtures.

## Actor behavior execution

The slice after 5a makes the actor's `spawn` body **run as compiled code** in the
container, between its spawn and despawn — the last mechanism before the corpus
`helloWorld` prints. Single execution path: the body is a real Cranelift function
the floor calls, not an in-process interpretation.

### The split lifecycle + behavior fn pointer

`ck_rt_run_actor` grows a third C-ABI parameter — a **nullable behavior function
pointer**:

```rust
pub extern "C" fn ck_rt_run_actor(
    name_ptr: *const u8,
    name_len: usize,
    behavior: Option<unsafe extern "C" fn()>,
) -> i32
```

The lifecycle sequence is still `single_actor_lifecycle(name)` — the same three
events, identities, kinds, and despawn reason as before — but the entry now
**splits it around the behavior**: it emits the two `ActorSpawned` events (root,
then child), calls `behavior` if it is `Some`, then emits the child's
`ActorDespawned`. The despawn moves to *after* the body runs, so the body executes
during the actor's life; the events themselves are untouched. A `None` pointer is
the order-5a trivial (empty) `spawn` — no body runs, three events as before. This
mirrors the in-memory `Runtime::spawn`, which likewise runs its `Behavior` closure
between the two events; the `single_actor_lifecycle_matches_the_in_memory_runtime`
unit test keeps the two sinks in lock-step. Calling the fn pointer is the one new
`unsafe` in the floor, confined to `entry.rs` with a SAFETY note: the pointer is a
codegen-emitted `extern "C"` function with no args and no return, valid for the
call.

### The behavior function — `ck_codegen`

`emit_actor_object(name, behavior)` now takes the actor's `spawn` body (Floor IR)
plus the intrinsic/dispatch maps (`Some(ActorBehavior { … })`), or `None` for an
empty `spawn`. With `Some`, it lowers the body into a **separate** local Cranelift
function `ck_actor_behavior` (`extern "C"`, no args, no return) using the *same*
effect walk a `-> Unit` `fn main` body uses (`emit_effect` → `emit_intrinsic_call`
→ `ck_rt_write_stdout`), and `main` takes that function's address (`func_addr`)
and passes it as the third argument to `ck_rt_run_actor`. An empty / absent `spawn`
lowers to an empty block, so `main` passes a null pointer (the trivial path is
preserved). The driver (`ck_driver::compile`) finds the actor's `spawn` slot,
recovers its resolved body from the resolver's new span-keyed `slot_bodies`
side-channel (a slot has no `FnId`), lowers it, and builds the `IntrinsicTargets`
+ `OpDispatch` over the closure exactly as the `fn main` path does — so a concrete
provider call (`StdoutLog::info`) and an interface call (`Log::info`, bound to its
sole provider by compile-time DI) both run inside a `spawn` body.

### Gating fixture

`crates/ck_driver/tests/actor_behavior_run.rs` runs `ckc run` on an `actor Main`
whose `spawn` body prints, in two cases — a concrete `StdoutLog::info` call and an
interface `Log::info` call — and asserts **both** the three-event `Main` lifecycle
on the meta stream **and** the exact stdout bytes, proving the body ran between
spawn and despawn. The empty-`spawn` fixtures (`actor_lifecycle`, `closure_run`)
stay green as the trivial null-pointer behavior (no stdout).

## The stdout native-leaf — `ck_rt::entry::ck_rt_write_stdout`

A C-ABI export beside the entries above:

```rust
pub extern "C" fn ck_rt_write_stdout(ptr: *const u8, len: usize)
```

This is the floor's **stdout native leaf** — the one irreducible instruction the
program substrate's stdout I/O bottoms out in, the Rust implementation of the
crossing intrinsic for the bootstrap ([runtime.md](../../runtime.md): the floor's
I/O leaves are Rust today, reached by FFI; only the bottom instruction swaps
language when the floor self-hosts). It materializes the `(ptr, len)` byte slice
at the C boundary (same `len == 0` early-out + justified `unsafe` `from_raw_parts`
+ SAFETY-comment pattern as `ck_rt_run_actor`) and writes those bytes **verbatim
to fd 1, flushed** — no newline added. The byte-writing core is factored into a
testable `write_bytes(impl Write, &[u8])` helper a `ck_rt` unit test drives
against an in-memory `Vec` and a temp-file fd, asserting the exact bytes round-trip
with no stray newline.

**Pending:** the CkLang call-lowering that targets this symbol (a `StdoutLog::info`
call lowering to a call of `ck_rt_write_stdout`) is a later slice. This slice adds
the primitive alone; no CkLang surface, provider, or effect is wired to it yet.

## Explicitly deferred to 5b

- The real per-actor **arena** footprint and whole-arena free on stop (5a's
  trivial behavior allocates nothing; the safe stand-in stays).
- The **`RuntimeState`** flush (live set + arena high-water) to the meta-stream
  file at binary exit.
- The **two-actor** sequential fixture proving the first actor's arena was
  reclaimed before the second spawned (no leak).
- Everything order-5 already deferred further out: behavior evaluation
  ([order 6](R1-executor-core.md)), `send` / `receive`, supervisor restart and
  the `Singleton` / `Bound` lifetimes, and the user-facing `spawn` return shape.
