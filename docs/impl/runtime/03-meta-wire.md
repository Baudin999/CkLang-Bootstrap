# 03 — Meta-stream wire format (landed mechanics)

> **⚠ SUPERSEDED IN PART (post-FS8).** Written in the `ck_rt` era. `ck_rt` (the Rust runtime library) was **deleted at FS8**: there is **zero Rust in the binary** — the floor is CkLang stdlib units (`Supervisor.ck`, `Meta.ck`, `Arena.ck`, …) lowered to a freestanding Alpine ELF, and **Rust is only the compiler**. The **Supervisor is the root actor** (not a `run` protocol/mechanism), the **Mailbox is the floor ring**, and the boot entry belongs in `Bootstrap.ck` **source** (a driver-hand-synthesized Floor-IR entry is drift). The wire **format** below is still current; read any "the floor library is `ck_rt`", "links against `ck_rt`", or `ck_rt_*`-as-live-floor as the CkLang floor over raw syscalls, and the codec/emit named `ck_rt::wire` / `ck_rt_boot` as the host-side decoder that now lives in `ck_wire`. Current model: [runtime.md](../../runtime.md) §"Bootstrap reality vs. destination" and [bootstrap.md](../../bootstrap.md).

The as-built record for slice [F4](F4-meta-stream-wire.md). After F4 the meta
substrate is alive end to end: a compiled binary emits observable `MetaEvent`s
to a file in the F3 bind-mount, and the host `ckc` driver streams them back in
real time. This doc records *what shipped* — the wire layout, where the codec
lives, the emit primitive's path-resolution and best-effort semantics, the
boot-emit call site, the host reader, the streaming proof, and one doc-vs-code
discrepancy found along the way.

## Wire layout

A **closed, per-variant binary codec** — both sides know every variant's layout
at compile time. No tags-as-varint, no reflection, no schema embedded in the
stream.

Each record on the wire (envelope timestamp added 2026-07-01):

```
+----------------------+---------------------------+----------------------+
| 4-byte LE body length | 8-byte LE emit timestamp | body (length bytes)  |
+----------------------+---------------------------+----------------------+
```

The length prefix width is `ck_rt::wire::LEN_PREFIX` (= 4); the timestamp width
is `ck_rt::wire::TIMESTAMP_WIDTH` (= 8). The **emit timestamp** is nanoseconds
since the Unix epoch, stamped by the floor (`emit::now_nanos`) when it frames the
record — the first field of the deferred common envelope (`wallclock`) noted on
`MetaEvent`. A single floor process stamps every record from the same clock, so
the host can subtract two records' timestamps to recover an **observed span**
that the floor genuinely measured — e.g. `ckc run`'s "app execution" figure is
the first `ActorSpawned` → last `ActorDespawned` delta
(`ck_driver::meta::observed_app_runtime`), the honest program runtime, distinct
from the host-side `docker exec` round-trip the reporter also shows. A clock that
predates the epoch or overflows `u64` degrades to `0` (emit's best-effort
stance — a missing timestamp costs an observed span, never the program).

The **body** is:

```
+-----------------+-----------------------------------+
| 1-byte variant  | the variant's fields, in order    |
| discriminant    | (each by a fixed per-type rule)   |
+-----------------+-----------------------------------+
```

Per-type field rules (all integers little-endian):

| Type | Encoding |
|---|---|
| `u32`, `ActorId` (`u32` newtype) | 4 LE bytes |
| `u64` (e.g. `ArenaHighWater.bytes`) | 8 LE bytes |
| `bool` | 1 byte (`0` / `1`) |
| `String` | `u32` length prefix, then the UTF-8 bytes |
| `Option<T>` | 1 presence byte (`1` present / `0` absent), then `T`'s bytes iff present |
| `Span` | three `u32`s: `file`, `start`, `end` |
| `DespawnReason`, `AssertKind` | 1 discriminant byte |
| `Vec<FailedAssert>` | `u32` count, then each entry's fields |

Reading is **read-length-then-read-bytes**. Every decoder returns `None` rather
than panicking on a short read, so a half-written record (the host polled
mid-write) simply decodes to `None` and the reader waits for the rest — it never
misparses and never crashes.

### Variants serialized

All ten `MetaEvent` variants **as they currently exist in `ck_rt`**, plus the
nested `FailedAssert`:

`ActorSpawned`, `ActorDespawned`, `MessageSent`, `MessageReceived`,
`AssertEvaluated`, `TestStarted`, `TestPassed`, `TestFailed`, `ArenaHighWater`,
`ArenaReclaimed`.

The two arena variants (discriminants `8` / `9`) landed with the per-actor arena
substrate (slice M-start, `../memory-model/M1-arena-substrate.md`):
`ArenaHighWater { actor: ActorId, bytes: u64 }` reports an actor's peak arena
footprint and `ArenaReclaimed { actor: ActorId }` marks its wholesale reclaim at
despawn.

Round-trip (`deserialize(serialize(e)) == e`) is asserted for every variant —
both kinds of `AssertKind`, both `Option` presences, parent `Some`/`None`, and a
non-empty `failed` list — in `ck_rt::wire`'s unit tests, and one-of-each plus the
framed form in the `meta_event_shape` gating fixture.

## Where the codec lives

`ck_rt::wire` (`crates/ck_rt/src/wire.rs`) holds **both directions** in one
module:

- `wire::serialize(&MetaEvent) -> Vec<u8>` / `wire::deserialize(&[u8]) ->
  Option<MetaEvent>` — body codec.
- `wire::frame(&MetaEvent, timestamp_nanos: u64) -> Vec<u8>` — the
  length-prefixed, timestamp-stamped wire record the floor appends.
- `wire::read_record(buf, from) -> Option<(wire::Record, usize)>` — the host's
  streaming parser: decode one record (a `Record { timestamp_nanos, event }`) at
  `from`, return it and the offset past it, or `None` if `buf` does not yet hold
  a complete record.

One source of truth means the floor-writer (linked via the `staticlib`) and the
host-reader (linked via the `lib`/rlib into `ck`) can never drift. `ck_driver`
already depends on `ck_rt`, so no new `EXPECTED_GRAPH` edge was needed.

## `emit_meta_event` — path resolution and best-effort semantics

`ck_rt::emit_meta_event(&MetaEvent)` (`crates/ck_rt/src/emit.rs`) is the floor
lowering of the user-level `Meta::emit` (the surface lands later; F4 ships only
the primitive + the stub boot emit). It serializes via `wire::frame` and appends
the record to the meta-stream file, **flushing after each event** (minimal host
latency).

**Path resolution.** The file path comes from the `CK_META_STREAM` env var
(`ck_rt::META_STREAM_ENV`). The driver sets it to `/work/meta.stream` inside the
container. **If the var is unset, or the path can't be opened/written, emit is a
silent no-op** — it never crashes or stalls the program it observes. This is
load-bearing for keeping F2's host-side codegen fixtures green: they run the
binary host-side with no `CK_META_STREAM`, so the boot emit no-ops and the
process still exits with the program's value (42 / 9). Verified: `ck_lower`'s
`literal_binary_exits_with_the_literal` and `arith_binary_exits_with_the_sum`
still pass.

The file is opened append-only per call (the floor stays stateless, holding no
handle across the program's lifetime); F4 emits a single event, so the per-call
open cost is irrelevant. A cached handle is a later-slice optimization if the
emit rate ever warrants it.

## Boot-emit call site

The stub boot emit hangs off **a new floor C-ABI export, `ck_rt_boot`**, that the
Cranelift-emitted `main` calls *before* the program body:

- `ck_rt::entry::ck_rt_boot()` (`crates/ck_rt/src/entry.rs`, alongside
  `ck_rt_exit_code`) emits exactly one `TestStarted` via `emit_meta_event`, then
  runs the env-gated streaming hold (below). Its export name is unique, so
  linking the floor rlib into the in-process test harnesses never clashes with
  their own `main` — same discipline as `ck_rt_exit_code`.
- `ck_codegen` (`crates/ck_codegen/src/lib.rs`) imports `ck_rt_boot`
  (`BOOT_SYMBOL`) and `build_main` emits a `call` to it as the first instruction
  of `main`, before the result is computed. The compiled `main` stays on the
  compiled side; the floor grows its body — the same shape F2 established for
  `ck_rt_exit_code`.

This keeps the "main stays compiled, floor grows its body" structure: codegen
adds one call instruction; all the behavior lives in the floor.

## Host streaming reader

`ck_driver::meta::StreamReader` (`crates/ck_driver/src/meta.rs`) is a
**dependency-free std poller** (tail-`-f`-style: re-read the file, decode any
newly completed records via `wire::read_record`) rather than an inotify crate —
simpler, portable, no new dependency, and ample for the bootstrap's tiny streams.
`StreamReader::poll` returns every record completed since the previous poll;
records still mid-write stay buffered until their trailing bytes arrive.

The container exec sets the env var: `ck_driver::container::exec` now passes
`-e CK_META_STREAM=/work/meta.stream` (file name `meta::META_STREAM_FILE`) on the
`docker exec`, so the product `ckc run` path produces the stream and the host can
read the same file through the bind-mount.

## Streaming proof — honest, not read-after-exit

The `meta_first_event` gating fixture (`crates/ck_driver/tests/meta.rs`) proves
the host reads the event **while the binary is still running**, not after it
exits:

1. Compile `fn main() -> Int { 0 }` (F1+F2), link against the floor staticlib,
   drop the binary in the per-container bind-mount, `ensure` the container.
2. Run the binary on a **background thread** (`docker exec` with both
   `CK_META_STREAM` and a deliberate boot hold set), reporting its exit code over
   a channel.
3. On the foreground thread, poll the host side of `meta.stream` until the first
   record decodes.
4. The instant the event arrives, assert the exec thread has **not** yet
   delivered an exit code (`try_recv` is `Empty`) — the binary is still alive.
   That is the proof: `docker exec` returns only when the process exits, so an
   `Empty` channel at event-read time means the read happened mid-run.

The "still alive" window is a **deliberate, env-gated floor hold**:
`ck_rt::hold_for_streaming_proof` sleeps for `CK_BOOT_HOLD_MS`
(`ck_rt::BOOT_HOLD_ENV`) milliseconds *after* the boot emit. The fixture sets
1500 ms. No env var → no sleep, so the hold is invisible to every production, F2,
and F3 run. The timing is real, not faked: the event is genuinely emitted, the
file is genuinely polled, and the hold genuinely keeps the process alive. The
fixture also confirms exactly **one** event streams (no more, no less) and that
the binary exits 0.

## Doc-vs-code discrepancy (resolved toward the code)

The F4 spec illustrates the first event as `TestStarted { id, rnd_seed: 0 }`.
The **implemented** `ck_rt` vocabulary is `TestStarted { actor: ActorId,
test_name: String }` — there is no `id`/`rnd_seed` on this variant. Per the slice
contract, `ck_rt` is the source of truth for the implemented vocabulary, so F4
serializes the **code's** shape and the stub boot emit uses
`TestStarted { actor: ActorId(0), test_name: "main" }` (root actor, stub name).
The spec's `{ id, rnd_seed }` was illustrative and predates the variant's current
field set; this doc is the reconciliation. (The `rnd_seed` field lives on the
seed-setup event family per the `seed`-keyword decision, not on `TestStarted`.)

## What did NOT change

- The in-process `MetaStream` (Rust `Vec`) used by `ck_rt::Runtime` /
  `run_actor` / `ck_cktest` is **untouched** — F4 adds the file wire *alongside*
  it; unifying the two is order 5's job.
- `unsafe_code` discipline holds: the wire codec and the emit primitive need no
  `unsafe`; `ck_rt`'s lone justified `#[allow(unsafe_code)]` is still only the
  `#[unsafe(no_mangle)]` exports in `entry.rs` (now `ck_rt_exit_code` *and*
  `ck_rt_boot`). `ck_driver` / `ck_lower` stay `forbid(unsafe_code)`.

See [F4 spec](F4-meta-stream-wire.md) for the design rationale and
[02 — container orchestration](02-container-orchestration.md) for the bind-mount
this slice writes into.
