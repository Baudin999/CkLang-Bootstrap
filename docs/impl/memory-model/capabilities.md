# Reference capabilities

What may be **mutated**, **shared**, and **sent**. This is the principled home for
the move/borrow checker that [stdlib/type_buffer.md](../../stdlib/type_buffer.md)
*defers*: `freeze` consumes a buffer and `send` moves a value because a single
capability rule says so.

> **Status: proposed.** This is the strongest candidate shape for the
> **ownership-model design pass** — the open work overlapping
> [todo #6 (actor-bounded resources / linear types)](../../../todo.md). It does
> **not** yet bind the language; when it locks it graduates into a `../` design
> doc, and [M4](M4-ownership-checker.md) flips 🚫 → ⬜.

## The problem it solves

CkLang has already committed to the hard guarantees:

- **No GC** — lifetime is structural ([arenas.md](arenas.md)).
- **No shared mutable state across actors** — the actor model.
- **Ownership-transfer on `send`** ([principles.md · No GC](../../principles.md#no-gc)).
- **Build-then-`freeze`**, where `freeze` consumes ([type_buffer.md](../../stdlib/type_buffer.md)).

Those are four faces of *one* question — "who may touch this value, and when?" —
and answering it ad hoc per feature invites exactly the inconsistency the language
rejects. A **reference-capability lattice** answers it once.

## The lattice (proposed: three states)

The mature precedent is **Pony's six reference capabilities**
(`iso`, `trn`, `val`, `ref`, `box`, `tag`), which statically guarantee
data-race freedom in an actor model **with no locks**. CkLang does not need all
six; for an AI-first, verbose-but-*simple* language, three carry the weight:

| Capability | Meaning | May mutate? | May alias (locally)? | May send to another actor? |
|---|---|---|---|---|
| **`uniq`** — mutable-unique | exactly one live reference (buffers, actor-local scratch, an actor's own `state`) | yes | no | **no** — `freeze` to `imm` first |
| **`imm`** — immutable-shared | deeply immutable, frozen | no | yes, freely | yes — serialized out, deserialized into the receiver's arena |
| **`tag`** — opaque identity | a name with no readable contents (`ActorId`) | no | yes | yes — the identity serializes |

**Surface (locked).** The `uniq` / `imm` split reaches the surface through
bindings and one operator, so the full lattice need not be spelled as keywords:
`let x` binds `imm`, `let mut x` binds `uniq`, and the single mutation operator
`with mut` mutates a `uniq` binding in place (`with` copies an `imm` value) —
locked in [syntax.md · Mutation](../../syntax.md#mutation-with-and-with-mut).
The lattice *semantics* and its static checker (below, [M4](M4-ownership-checker.md))
remain the proposed part; the surface they project onto is fixed.

`freeze` is the one capability *transition*; `send` is a *transport* across
actors, not a capability change:

- **`freeze` : `uniq` → `imm`.** A uniquely-owned mutable value becomes immutable.
  Because it was unique, no other reference can observe the change, so the result
  is safely shareable. This is **Pony's `trn → val`** (`trn` = "transition",
  write-unique, consumed into the immutable `val`). `StringBuf.freeze() -> String`
  is exactly this.
- **`send` : serialize → transmit → deserialize.** A send never moves memory
  between actors — they may run on different servers, so the only universal
  transport is to serialize a value, ship the bytes, and deserialize a fresh copy
  into the receiver's own arena. Only *values* cross: an `imm` value (an
  independent copy on the other side) or a `tag` (an `ActorId` serializes to an
  address). A `uniq` buffer is **not** sendable — a write-only builder is not a
  serializable value; you `freeze` it to `imm` first and send that. This
  *derives* the locked [type_buffer.md](../../stdlib/type_buffer.md) "buffers not
  sendable" rule rather than restating it.

  Ownership-transfer-on-`send` ([principles.md · No GC](../../principles.md#no-gc))
  is the **semantic** — the sender gives up access to what it sent — not a
  physical pointer move. It buys no-aliasing across the send boundary whether
  local or remote, and it *licenses* a co-located **zero-copy optimization**: when
  the runtime can prove sender and receiver share an address space it may skip
  serialization and hand over the block (the same family of as-if rewrite as
  [R10](../runtime/R10-as-if-optimizer.md)), sound precisely because the sender
  promised not to touch it again. **Copy-on-send is the baseline; zero-copy
  cross-actor sharing is that optimization, and is not implemented yet** — the
  capability is described here, the first cut copies.

`uniq` unifies buffers, scratch, and an actor's own `state` — all "one live
reference, mutable," and none sendable as-is (each becomes sendable only by
`freeze`ing to `imm`). Use-after-move — touching a `uniq` value after it was
consumed by `freeze` or given up by `send` — is the single error this checker
reports.

## Why not full Rust lifetimes

Borrowing with lifetime parameters is the most expressive option and the wrong
one here: it is the cognitive-cost ceiling, and CkLang's bet is *verbose but
simple*, legible to an AI author. Three named capabilities with two transitions
are greppable and explainable; `<'a, 'b: 'a>` is not. The language already made
this trade in the small (no per-actor provider binding, no `Self` keyword); the
memory model makes it in the large.

**Project Verona** (Microsoft Research) is the closest research analogue to where
this lands: regions owned by `iso` entry-points, immutable data shared freely,
concurrent owners (`cown`s) gating mutation — regions + actors + ownership with no
per-object GC, which is precisely CkLang's committed shape. Verona is the system
to track as this proposal matures.

## A lighter safety net: generational references

> **Status: research option**, for the cases a static lattice cannot cover (a
> reference whose validity depends on runtime control flow).

**Vale's generational references** attach a generation counter to each allocation
slot; a reference is `(pointer, generation)`; a dereference checks the generation
still matches and **fails loudly** otherwise. This is a cheap *runtime* check, not
a borrow checker. It fits CkLang's
[four-failure-mode model](../../principles.md#failure-modes-and-the-observation-axis)
cleanly: a generation mismatch is a *defect* → it `Panic::raise`s a catastrophic-condition error (a panic
that breaks the stack) and is **emitted to the meta substrate**
([determinism-and-observability.md](determinism-and-observability.md)) — the bug
is caught *and* the AI sees it, rather than corrupting memory silently. Whether
CkLang needs this at all depends on how much the static lattice covers; held as a
fallback, not a commitment.

## What this earns

- **Data-race freedom, no locks** — the Pony guarantee: only `imm` copies and
  `tag` identities cross actor boundaries; mutable values do not cross at all —
  you `freeze` to `imm` first.
- **`freeze` / `send` become checked, not merely intended** — the buffer spec's
  "use-after-`freeze` is a compile error" gets a checker that issues it.
- **Uniform rule** — one lattice explains buffers, actor `state`, sends, and
  frozen values, instead of four bespoke rules.

## Open questions

- **Lattice size.** Three states, or is a read-only borrow (Pony's `box`) needed
  for passing a value to a pure helper without moving it? Likely yes for
  ergonomics; that is the first candidate fourth state.
- **Annotation surface.** Explicit capability annotations (greppable, AI-first) vs.
  inference (terser, less predictable). Lean explicit, infer the obvious.
- **Interaction with effect rows.** Capabilities and effects are both
  "what a function is allowed to do"; whether they share notation or stay separate
  is open.
- **The generational-reference fallback** — needed or not.

## Slices

[M4 — Ownership / capability checker](M4-ownership-checker.md). Spans
([M5](M5-spans.md)) are a borrowed view and depend on whatever this lattice
decides about aliasing.
