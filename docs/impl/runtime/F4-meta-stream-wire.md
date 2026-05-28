# F4 — Meta-stream wire format + floor `emit_meta_event`

| | |
|---|---|
| **Phase** | Foundation — execution + floor |
| **Order** | 4 |
| **Status** | ⬜ not started, design locked |
| **Depends on** | [F3 — Container scaffold](F3-container-scaffold.md) (bind-mount this slice writes to) |
| **Front-end prerequisite** | — |
| **Landed-mechanics doc** | `03-meta-wire.md` (written when this slice lands) |

The fourth foundation slice and the first content-bearing floor slice: define the `MetaEvent` wire format, expose `emit_meta_event` from the floor library, and stream the events from the container back to the host harness. Part of the [runtime slice cascade](README.md). After F4, the binary can emit observable events and the host can consume them — the meta substrate is alive end to end.

## Goal

1. **Wire format.** Per-type generated serialization, one routine per `MetaEvent` variant, locked-shape per [[project_bounded_collections]]'s static-schema rule. No tags, no varints, no schema embedding — both sides know every variant's layout at compile time. The host's deserializer is the symmetric per-type routine.
2. **Floor `emit_meta_event`.** The floor library exposes `emit_meta_event(&MetaEvent)`. It serializes via the per-type routine and writes a length-prefixed binary record to `/work/meta.stream` (inside the container, in the bind-mount from F3). One write per event; the file grows append-only for the binary's lifetime.
3. **Host stream consumer.** `ck` opens `/work/meta.stream` on the host side (the same file via the bind-mount) and streams events as they're written — inotify on Linux, or `tail -f`-style polling as the portable fallback. Each length-prefixed record is read, deserialized into a `MetaEvent`, and pushed to the harness's stream consumer.
4. **The first emitted event.** F4 doesn't need real runtime semantics — it just needs *something* to emit so the wire is testable. The stub floor's entry point (from F2) emits a single `TestStarted { id, rnd_seed: 0 }` immediately after the binary boots, then exits. Real `emit_meta_event` call sites grow with later slices (`ActorSpawned` in R1's substrate, `AssertEvaluated` in R2's test fn, etc.).
5. **Backpressure / blocking semantics.** The file write is buffered but flushed after each event so the host sees events with minimal latency. If the host falls behind (slow reader), the file just grows; no blocking the binary. If the host crashes mid-stream, the file is the durable record of what was emitted — replayable.

## Gating fixture

`meta_first_event.cktest` — a `fn main() -> Unit { }` binary compiled via F1+F2 boots in the F3 container; the floor library emits a `TestStarted { id: <test-id>, rnd_seed: 0 }` before main; main runs (no-op); the binary exits; the host has read one `TestStarted` event from `/work/meta.stream`. The fixture asserts:

- One event seen, no more, no less.
- The deserialized event's `id` matches the test's id (passed in via the binary's command-line or env).
- The host saw the event *while the binary was still running* (not just after-exit) — i.e., real streaming, not "read file at the end."

A second fixture, `meta_event_shape.cktest`, exercises serialization round-trip: a binary that emits one of each `MetaEvent` variant (using stub values), host reads and deserializes them all, equality check on each.

Goldens under `tests/meta/`.

## Scope

- **In:** the `MetaEvent` wire format (per-type serializers, deterministic byte layout); the floor library's `emit_meta_event` primitive writing to `/work/meta.stream`; the host's streaming reader; the two gating fixtures.
- **In:** the stub `TestStarted` emit at binary boot — enough to prove the channel works.
- **Out:** real `MetaEvent` call sites for actor lifecycle, assert, send/receive, etc. — those land per the slice that introduces the corresponding language feature (R1 for `ActorSpawned`, R2 for `AssertEvaluated`, R10 for `MessageSent`/`MessageReceived`).
- **Out:** the trap reconciler — the harness's matching logic for fixture expectations. The harness consumes the stream; the matching against expected events is its own surface ([compiler-level-testing](../../compiler-level-testing.md)) — F4 only delivers events to the consumer.
- **Out:** the assertion / panic / send mechanisms in the floor library — those are R1+ work. F4 only adds the emit primitive and proves the wire.

## Blocked on

- **`MetaEvent` variant shapes.** [docs/meta-substrate.md](../../meta-substrate.md) has the canonical vocabulary; F4 codegen produces serializers for the locked variants. If any variant is still being designed when F4 lands, codegen for it is deferred to the slice that introduces its emit site.

## Locked stance

- **File in the bind-mount, NOT stderr** (user lock, 2026-05-28; corrected from a stale cross-session AI claim). The bind-mount carries both directions of the host↔container channel — binaries in (F3), meta events out (this slice). Single mechanism, no separate transport.
- **Length-prefixed binary records** as the wire shape. Each record: 4-byte little-endian length, then `length` bytes of the serialized variant. Binary-safe; no escaping; deserialization is read-length-then-read-bytes.
- **Per-type generated serialization** ([[project_bounded_collections]] static-schema rule). One serializer + one deserializer per `MetaEvent` variant. No reflection. No schema embedded in the stream — both sides know the closed vocabulary at compile time.
- **`emit` IS `send`** ([[project_synthesis_framing]]). The floor's `emit_meta_event` is the lowering of the user-level `Meta::emit(event)` (and the ambient `Assert::*` calls). There is no separate "log" mechanism; meta events are ordinary actor messages addressed to the meta provider, and the floor's primitive writes them to the wire.

## Open

- **`MetaEvent` schema versioning across container/host mismatches.** Today the host (`ck` binary) and the floor library (linked into compiled binaries) build from the same source tree, so the schema is always in sync. When/if we have remote binaries built from older sources, the schema mismatch becomes real. Skip until it bites.
- **Multiple concurrent binaries in one container.** F4 hardcodes `/work/meta.stream` as the file. If two `ck run` invocations execute simultaneously inside the same container, they collide. Either serialize them at the driver, or namespace the file (`/work/meta-<pid>.stream`). Pick when concurrent-run becomes a real workload; until then, the driver runs them sequentially.
- **Stream-tail mechanism portability.** Linux: inotify. macOS: kqueue. Other: polling. Bootstrap host is Linux-only ([[project_local_training]]), so start with inotify; portability follows when needed.
