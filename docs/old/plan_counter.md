# plan_counter.md — actor-to-actor messaging (`counter` runs)

Work item **#2** (see [plan.md](plan.md), work order). Everything is CkLang over
the mailbox ring; a `send` **serializes** (only `imm` values + tags/ActorIds
cross); the only native seam is the raw syscall.

## Goal

Make `tests/corpus/counter` run: two actors exchanging typed messages through one
mailbox — deterministic count, a 2-actor lifecycle on the meta stream.

## Steps

1. **MA3c-3 — `send` lowering** ([plan.md](plan.md) row 14c, the one remaining
   checkpoint): lower `.send(msg)` to `Mailbox::enqueue2` under the envelope, the
   tag stamped **statically** off the target's receive set (typing already done at
   MA2c — `.send` type-check, receive-set table, E0736). First target: a
   **self-send**, so `send_pending` graduates from its honest
   `LowerError::SendUnsupported` stop into a real enqueue. NOTHING SPINS
   (mailbox-full = raise).
2. **MA4 — multi-actor** ([plan.md](plan.md) row 14d): `Supervisor.ck` spawns a
   *child* (id allocation, child arena), and a cross-actor `send`
   serialize→transmit→deserialize through the codec in CkLang over `Bytes.ck`.
3. **`counter` front-end gaps** (`tests/corpus_test_run/counter/trap.md`): `match msg { … }`
   inside `receive<CounterMsg>` isn't parsed (E0062/E0063/E0048);
   `CounterMsg::Inc` variant-path-as-expression (E0052/E0055); `stop()` unbound.
   Close each and ratchet `trap.md` down.

## Design that is already settled — apply, do not re-open

- Spawn-return shape is **derived from the actor's `const lifetime`** (manifest
  typing), not chosen; `Singleton` is compiler-checked (closed-modules posture); a
  `Bound` child dies with its parent because cleanup **is** actor-death + arena
  reclaim (no GC). See [docs/actors.md](docs/actors.md#actor-lifetime).
- Transport v1 is **Mailbox only**
  ([docs/actors.md](docs/actors.md#inter-actor-transport)).
- **A `send` is a buffer copy, not a pointer transfer.** CkLang has no heap, no
  GC, and **no pointers**: an actor owns one fenced region and every value —
  `String` included — is a `(position, length)` where the position is an
  **offset** relative to the region base. `serialize` copies the payload bytes (a
  `String`'s content travels inline); the receiver adopts the buffer at its own
  base and every relative position rebases for free. There is **one copy rule** —
  no codec-vs-copy split, no address word to omit — the shape (from the target's
  `receive` tag) gives the extent. See [plan_values_02.md](plan_values_02.md) §4.

## Gate / done-when

`tests/corpus/counter` runs freestanding: the counter actor receives `Inc`/`Report`,
replies through `sender`, `stop()`s; `Main` drives it and receives the reply; the
meta stream shows `MessageSent`/`MessageReceived` + the 2-actor lifecycle. Added to
`RUNTIME_TESTED`; `trap.md` retired.

## Sources

[plan.md](plan.md) rows 14c/14d · `tests/corpus/counter` + `tests/corpus/send_pending`
· [docs/actors.md](docs/actors.md).
