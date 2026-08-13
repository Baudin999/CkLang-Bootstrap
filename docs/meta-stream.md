# The meta stream — assert and observability

The second substrate. A CkLang program runs on two: the **program substrate**
(what it computes) and the **meta substrate** (what it observes about itself).

**SOLL** — what the language intends. Every claim cites its authority.
**IST** — what the compiler does today; the [capability matrix](../tests/capability/)
is the store, this section is the index into it.

The locked record is
[decisions/decisions-assert-model.md](decisions/decisions-assert-model.md).

---

## SOLL

### An assert is neither an error nor a panic

> An `assert` is neither a returned error nor a raised panic. It is information
> about the running process — an observation emitted to the meta substrate.
> — `decisions-assert-model.md:17-22` (the third category, LOCKED)

It does not change what the program computes or returns. Type systems verify
code; asserts verify data — we will not have a type for every value.

The taxonomy, complete:

| substrate | category | mechanism |
|---|---|---|
| program | the happy path | ordinary return |
| program | an accountable failure | a returned error ([errors.md](errors.md)) |
| program | an unaccounted failure | a raised panic |
| meta | an invariant observation | `assert`, emitting a `MetaEvent` |

### Two shapes, told apart by op name and never by case

- **soft asserts** — non-fatal: emit and continue.
- **`Assert::guard`** — fatal: narrows the type on success, raises
  `AssertViolation` on failure.

`guard` narrows through a fixed recognised predicate set: type-level (`is`,
`is not`, `or`) and value-level (`==`, `!=`, `||`). `not` is type-level only.

`AssertViolation` is `record AssertViolation composes Error {}` — bare,
catchable by type, and it contributes **no `effect Panic`**. `Assert` is
ambient and signature-invisible: never `effect Assert`, never a row entry. That
is load-bearing for the "drive raises to zero" gate.

Non-fatal is not non-blocking: an unexpected untrapped soft-assert failure fails
the suite. The commit gate is a local poison-flag check, not a meta-stream
consumer — detection is not recovery.

`Assert::*` is legal anywhere a statement is legal.

The provider seam is what keeps asserts live in release: the test provider does
the heavy lifting, and the production default provider is OTEL. There is no
hardcoded strip.

### The `Meta` effect

Contract: `emit`, `subscribe<T>`, `unsubscribe<T>`, with a bundled `test {}`
mock like every other effect.

Every `MetaEvent` carries a common envelope — `trace_id`, `actor`, `site`,
`wallclock`, `mode_emitted`.

`MetaEvent` is a **closed** sum type (the Closed Modules principle). Custom
telemetry is a parallel user-declared effect, never an extension of this one.

Emission is mode-gated (`release` / `dev` / `debug`) per variant — modes gate
*emission*, never code shape. The one exception is `AssertEvaluated`, which is
provider-gated rather than mode-gated.

The control channel (`send_to`, `call_endpoint`, `change_supervision`,
`reload_module`, `start_recording`, `stop_recording`, `replay`) makes the
substrate bidirectional. Authorization is provider-side, defaulting to a local
Unix socket.

### Why it exists

Observability is a runtime guarantee, not a library choice: every program emits
a structured meta stream by construction (`docs/00_why.md:37-41`). It is the
substrate an AI author reads to verify and self-correct — the "observes 2030s"
half of the language's one-line description.

Allocation observability is designed but **not landed**: `ArenaHighWater`,
`MessageAllocated`, `BufferFrozen` and `ArenaReclaimed` are proposed additions
that would turn leaks and churn into stream patterns rather than hunted bugs.
— `docs/impl/memory-model/determinism-and-observability.md:10,44-62`

### Determinism makes replay real

Handles are arena-relative `(arena-id, offset)`, never absolute pointers, so an
arena is relocatable and snapshot-able: a `memcpy` is a valid snapshot with no
pointer fix-up, and replay is stable. Handles are intra-arena only — `send`
copies, so no cross-actor arena reference exists; the only identity that
crosses is a tag or `ActorId`.
— `docs/impl/memory-model/determinism-and-observability.md:24-31,73-75`

That property is currently defeated at one door: **DET-9** (owner-confirmed,
2026-08-13, LIVE) — `Floor::mmap`'s ASLR base is program-observable through
`Region.offset` as an ordinary `usize`, so a pure program can return a
nondeterministic result. The row in
[plan_determinism.md](../plan_determinism.md) is the store.

---

## IST

### Gates

| what | gate |
|---|---|
| the meta stream is emitted and well-formed | `ck_driver/tests/meta.rs` |
| stdout emission from a freestanding binary | `ck_driver/tests/stdout_run.rs` |
| the emitted object is reproducible byte for byte | `ck_driver/tests/reproducible_emit.rs` |
| soft asserts through `ckc test` | `tests/corpus_test_run/` |

The stream itself is written to `meta.stream` at the repo root when a corpus
app runs.

### Cells

`tests/capability/` has no meta-stream cells. Any claim about which events are
emitted today must be probed, and the probe becomes a cell.

---

## Open (owner)

- The exact field shapes of `AssertEvaluated` and `TestFailed` — intent locked,
  fields open. `decisions-assert-model.md:262-281`
- The name of the failure payload (`AssertViolation` vs `AssertFailed`) is
  recorded as open in the decisions file while `assert.md` had already settled
  on `AssertViolation`. `decisions-assert-model.md:195-201`
- Active test orchestration — test-provider-driven mutations, `seed fn`, stack
  snapshots — is a stubbed, undesigned surface; and whether tests emit to the
  main `Meta` or to a dedicated test-meta layer is open.
  `decisions-assert-model.md:225-247`
- Transaction granularity beyond message-handler-as-transaction. The scope
  itself is decided (deferred-transaction form, 2026-05-26): the unit over which
  asserts aggregate is the entire call chain from the actor's trigger. The
  machinery is deferred. `decisions-assert-model.md:160-173`
- Not in v1, by decision: the wire format, AI-client integration protocols,
  live-patching hints, per-actor mode override, mid-flight mode switching, event
  schema versioning, backpressure beyond bounded mailboxes, persistent event
  storage.
