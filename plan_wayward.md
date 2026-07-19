# plan_wayward.md — the wayward: fixed rotating ways over one region

This settles the **wayward** (owner coinage, owner directive 2026-07-19): the
fixed rotating slot-buffer that reconciles data of **undetermined size** with
**bounded-everything**. It is a library, not a mechanism: pure CkLang over
`Alloc` offset arithmetic — no new surface, no new floor leaf, no compiler
knowledge. `Wayward.ck` / `Wayward.ckh` (tests/corpus/stdlib) are the canonical
implementation; when this doc and that source disagree, the source wins.

It is not a log. It is the set of rules the construct obeys, stated once.

## 0. The one principle — the stream is unbounded, the memory is not

Bounded-everything forbids an unbounded buffer, yet a file whose size you do
not know — a socket, a pipe — is an unbounded stream. The wayward is the
reconciliation: **K fixed slots ("ways") laid end-to-end over ONE region**. A
chunk is slotted into the current way for processing; the cursor rotates; after
K rotations the oldest way is reused — it rotates out. A gigabyte streams
through `K × slot_size` bytes of fixed scratch, never a byte more. No
allocation per chunk, only rotation.

The model is the owner's, named for hardware ways (a set-associative cache, a
NIC descriptor ring): the ring does not grow when the world is bigger than the
ring; slots recycle. Deliberately **slot-grain, not byte-grain**: a classic
byte-ring (read head + write tail, wrap mod size) lets a record straddle the
physical wrap point, forcing split-read handling on every consumer. At slot
grain a syscall always fills one contiguous, slot-sized `Region`; straddling
exists only across chunk boundaries, and `lookback` answers it (the previous
K−1 ways stay resident until rotated out). The grain of a region walk is a
SOURCE decision (the word-grain lesson, plan.md).

## 1. The surface — three ops, all pure offset arithmetic

- `current(region, slot_size, head) -> Region` — the active way:
  `Alloc::slice(region, head * slot_size, slot_size)`. No syscall, no
  allocation.
- `rotate(head, slot_count) -> usize` — the NEXT cursor, compare-and-wrap
  (never `%`). Functional: nothing mutates; the caller threads the cursor,
  exactly as `Arena` threads its cursor.
- `lookback(region, slot_size, slot_count, head, k) -> Region` — the way `k`
  rotations back, `k < slot_count`, wrap without underflow.

**Policy-free by design.** The wayward does not know about EOF, does not track
how full a way is, does not decide when to rotate — those are stream-shaped
decisions and belong to the caller (EOF is `read_bytes` returning 0; the drive
loop carries a declared bound). A consumer that wants a filled-length per way
writes a small record over the wayward; the core does not grow.

## 2. The fence contract

Size the backing region so `slot_size * slot_count ≤ region.size` — the
caller's proof obligation, like `Arena`'s `cursor + bytes ≤ size`; the
ring-fence pass owns the defensive backstop. Because a way is exactly
`slot_size` bytes, a syscall reading into `current` can never be asked to
overrun: the fence discipline is true by construction at every IO boundary.

## 3. The ABI-forced spelling (measured, 2026-07-19)

`record Wayward { region, slot_size, slot_count, head }` (5 words) is the
**caller's model**: constructed as a record literal, fields projected freely
within one fn. It does NOT cross fn boundaries as one value, because the
bootstrap record ABI reliably crosses only 2-word records: a 5-word return is
a clean codegen error, and a 5-word **by-value argument compiles then
segfaults** (debt #50 — a soundness hole deserving a compile-error guard until
the `ValueRepr::Record` word-list ABI of the function-calls slice is
completed). So each op takes the `Region` plus the scalar geometry it needs
(every argument ≤ 2 words). When the record ABI lands, the ops MAY be
re-spelled over `w: Wayward` — a re-spelling, not a semantic change.

## 4. The purity ruling (owner, 2026-07-19)

**An actor holding a wayward is classified UNPURE and dangerous.** Not for
memory safety — the fence holds; you cannot fall out of bounds — but
semantically: a way's contents are time-varying (rotation replaces them with
different valid bytes) and coupled to outside IO, so the actor's behavior is
not a pure function of its message history.

**Purity is restored at the send boundary with ZERO new mechanism.** A
`Region` never crosses a send; every message is a bounded value, copied and
rebased. An unpure actor therefore terminates the unboundedness by converting
stream chunks into bounded values before messaging. Consequences:

- Pure actors are **deterministic and replayable from their message log
  alone** — the meta-substrate's replay boundary is exactly this
  classification. Unpure actors are where recording must capture inputs, not
  just messages.
- Supervision pressure concentrates on the unpure rim; pure actors crash only
  on logic bugs.
- Whether the classification is declared or derived (an actor is unpure iff
  its handlers reach IO / hold a wayward in `state`) is an owner decision at
  the actors phase. **Fold this section into `plan_actor.md` when that phase
  opens.**

## 5. Deferred — the two-cursor form

A read head AND a write tail (occupancy, full/empty) is the producer/consumer
discipline — needed only when filler and drainer advance independently (a
socket filling ways while a handler drains; the NIC-ring analogy's second
party). That is the actors phase. It layers on as ordinary CkLang — a small
record over the same region and the same arithmetic — and must not be built
speculatively before the second independent party exists.

## 6. Witnesses (landed stones, wip_v2)

- `io_file_wayward` — a 1000-byte file streamed through a 4-way × 256-byte
  wayward (not slot-aligned: 3×256+232, then EOF), checksum + lookback
  residency proven, exit 42. First runtime proof of `Floor::read_bytes`.
- `io_tcp_wayward` — 768 bytes of TCP stream through the same wayward with
  short-read-tolerant accumulation (`while<8>` over 3 expected chunks), both
  directions verified. The composition proof: TCP receive is a wayward loop.
