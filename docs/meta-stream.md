# The meta stream — assert and observability

The second substrate. A CkLang program runs on two: the **program substrate**
(what it computes) and the **meta substrate** (what it observes about itself).

**SOLL** — what the language intends. Every claim cites its authority.
**IST** — what the compiler does today; the [capability matrix](../tests/capability/)
is the store, this section is the index into it.

[decisions/decisions-assert-model.md](decisions/decisions-assert-model.md) is
the record of the **superseded** assert model, and carries an OVERTURNED banner
saying so. Read this file for the law.

---

## SOLL

### Assert is an actor

> **Owner ruling, 2026-08-13.** `Assert` **is an actor.** A `test fn` carries
> `effect Assert` in its row. `Assert::check(cond, msg)` is the effect
> operation, and it **sends** to the Assert actor. Results aggregate in that
> actor's state across a run and are reported at the end.

Everything follows from that and nothing needs a new mechanism:

- An assert is a **message**, so it obeys the actor laws already in
  [actors.md](actors.md) — a typed copy into a bounded mailbox, dispatched by
  the tick, with a computable size like every other message.
- Aggregation is **actor state** — actor-scope `let mut`, the only mutable
  persistent state there is (lock B16). A run's results are that state; the
  end-of-run report is a read of it.
- `effect Assert` is an **ordinary row entry**. Asserting is visible in a
  signature, like every other effect, and resolves to a provider like every
  other effect ([effects.md](effects.md)).

This overturns the ambient, signature-invisible model: there is no
"signature-invisible" effect, and the "drive raises to zero" gate no longer
leans on one.

### An assert is still neither an error nor a panic

It does not change what the program computes or returns. Type systems verify
code; asserts verify data — we will not have a type for every value.

| substrate | category | mechanism |
|---|---|---|
| program | the happy path | ordinary return |
| program | an accountable failure | a returned error ([errors.md](errors.md)) |
| program | an unaccounted failure | a raised panic |
| meta | an invariant observation | `Assert::check`, a send to the Assert actor |

Non-fatal is not non-blocking: an unexpected, untrapped assert failure fails the
suite. Detection is not recovery.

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

There is **no allocation to observe.** The `ArenaHighWater` /
`MessageAllocated` / `BufferFrozen` / `ArenaReclaimed` proposals in
`docs/impl/memory-model/determinism-and-observability.md:10,44-62` were written
against the cursor-era model and are **superseded**: under DET-6's slot ruling
memory is reserved when the application starts and nothing is acquired,
reclaimed or leaked while it runs, so the footprint is a compile-time number
([sizes.md](sizes.md)), not a stream pattern to hunt. Recorded here so the next
reader does not implement them.

### Determinism makes replay real

Every value occupies a slot whose `(offset, size)` the **compiler** computed
under the one Σ-offset record law ([sizes.md](sizes.md)) — there are no
absolute pointers, no arena ids, no relocation, and no runtime identity to fix
up. The snapshot property follows directly: a unit's plex is a byte range at a
compile-time offset, so a `memcpy` of it is a valid snapshot with no pointer
fix-up, and replay is stable. Nothing references across unit boundaries —
`send` copies, so the only identity that crosses is a tag or `ActorId`.
(The older `(arena-id, offset)` handle/relocation narration from
`docs/impl/memory-model/determinism-and-observability.md:24-31,73-75` was
cursor-era vocabulary; under DET-6's slot ruling the property holds without
any runtime handle at all.)

**IST —** that property is currently defeated at one door: **DET-9**
(owner-confirmed, 2026-08-13, LIVE) — `Floor::mmap`'s ASLR base is program-observable through
`Region.offset` as an ordinary `usize`, so a pure program can return a
nondeterministic result. The row in
[plan_determinism.md](../plan_determinism.md) is the store.

---

## IST

### The assert chain is connected at the ends, not in the middle

Stated plainly, because the SOLL above is a destination and not a description:

- the test chain **runs** — `ckc test` compiles a freestanding binary whose
  `ck_entry` calls the CkLang `Test::run_one` per test and dispatches each body
  through `intrinsic.call_indirect`, so a false predicate fails the suite
  (slices 1–2);
- effect rows **denote** — `Assert` is an ordinary source effect in the stdlib
  and a row entry naming nothing is E0506 (slice 3a);
- the row is **not the channel** — it carries no provider instance, so
  `Assert::soft_check` is still reached through `Test.ck`'s ambient cell. That
  is the superseded model, still in the code, and it is what slices 3b/3c
  replace (see [testing.md](testing.md) for the four-slice order);
- **there is no Assert actor.** The `ckc test` entry starts no actor and drives
  no recurrence, and `Actor::start` / `.send` are actor-body rewrites that a
  `test fn` body cannot reach — probed, 2026-08-13.

The cells `test_fn_row_names_an_undeclared_effect`,
`test_fn_row_names_the_assert_effect` and `test_fn_body_is_inert_on_the_run_path`
pin this. Read them; do not restate them here.

### The raise trail rides the stream, and its guard is not yet proven dead

The raise trail — the frames behind a raise, spans only, no strings in the
binary (#46(3)) — is framed in CkLang and rendered by the driver. Its capacity
is **derived from the stack's own compiled depth**, one fold, and appends are
cell stores in a branch the program had already taken (#46(2), landed at 2c):
no magic capacity, zero happy-path instructions.

**DEBT, flagged 2026-08-15 against the MANDATORY RULE.** The guard on that
capacity is proven dead only over the **app's** modules: a raise chain running
through the stdlib can still truncate the **report**. A truncatable report is
not the design — it is a live shortfall. **Retirement:** widen the fold beyond
app modules, or refuse unpriced raising chains (#46(2)); tracked in
[plan_call_stack.md](../plan_call_stack.md) and gated on the placement family
(#51 r1).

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

`test_fn_row_names_an_undeclared_effect` · `test_fn_row_names_the_assert_effect`
· `test_fn_body_is_inert_on_the_run_path`.
There are no cells for which `MetaEvent`s are emitted; probe, and the probe
becomes a cell.

---

## Open (owner)

- The Assert actor's own shape: the message type, its `concurrency(R)`, and
  what the aggregate state records. The 2026-08-13 ruling settles the model,
  not the declaration. Blocked on 3b/3c ([testing.md](testing.md)), not merely
  unwritten.
- The `Assert` operation roster. `Assert.ck` declares `check` / `equal` /
  `guard`; codegen's assert tier lowers `check` and `equal` only, so `guard` is
  declared-not-implemented. The owner's slice-5 sketch writes `Assert::true`,
  which is in neither set. Which names the roster carries is unruled.
- The exact field shapes of `AssertEvaluated` and `TestFailed` — intent
  settled, fields open.
- Whether `Assert::guard`'s narrowing survives the move to an actor. Narrowing
  needs a *result* at the call site, and a send has none, so the fatal shape
  and the narrowing predicate set both need re-ruling. Recorded, not resolved.
- Whether tests report through the main `Meta` or through the Assert actor
  alone.
- Active test orchestration — test-provider-driven mutations, `seed fn`, stack
  snapshots — is a stubbed, undesigned surface.
- Not in v1, by decision: the wire format, AI-client integration protocols,
  live-patching hints, per-actor mode override, mid-flight mode switching, event
  schema versioning, backpressure beyond bounded mailboxes, persistent event
  storage.
