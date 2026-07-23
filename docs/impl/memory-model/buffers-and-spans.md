# Buffers & spans

The two ways to touch memory without churning the arena: **buffers** build an
immutable value incrementally, and **spans** view existing memory without copying.
Building and viewing are the two halves a real program (a parser, a serializer, a
codec) spends most of its allocation budget on, so getting both cheap is where the
memory model pays off in practice.

## Buffers — the build path (locked)

The contract is locked in [stdlib/type_buffer.md](../../stdlib/type_buffer.md):
`Buffer<T>` freezes to `List<T>`, `StringBuf` freezes to `String or EmptyString`,
`freeze` consumes the buffer (move), buffers are write-only and `let mut`-marked.
This doc is the **implementation view** of that contract.

- **Arena-backed.** A buffer's backing storage is allocated in the actor's scratch
  arena ([arenas.md](arenas.md)). `push` bumps within that storage; regrowth
  chains or reallocates a larger block (the [arena growth question](arenas.md#large-objects-and-growth)).
- **`freeze` adopts storage in place.** Because the buffer is `uniq`
  ([capabilities.md](capabilities.md)), `freeze` hands its block to the immutable
  result with no copy and no second allocation — the block's capability flips
  `uniq → imm`. This is what makes "build then freeze" zero-copy rather than a
  build-then-copy.
- **The precedent is Clojure transients** — `(transient v)` → `conj!` → `persistent!`:
  a thread-confined mutable builder with a one-way move to an immutable value.
  CkLang's `Buffer`/`freeze` is the same shape with arena backing and a
  capability-checked move.

### Proposed: small-buffer optimization

> **Status: proposed** (perf, not contract — invisible to the surface).

Most strings and lists are tiny. A buffer (and the frozen value) can store up to a
small inline threshold **without touching the arena at all**, spilling to an arena
block only when it grows past the threshold. This is **SSO** (libc++/libstdc++
`std::string`, Rust `smolstr` / `smallvec`). High hit-rate, cheap, and entirely
under the surface — it changes *where* bytes live, never the visible semantics, so
it is the benign kind of optimization (contrast the banned covert-cost optimizer
in [type_buffer.md](../../stdlib/type_buffer.md)).

## Spans — the view path (proposed)

> **Status: proposed.** A span design decision **changes the `String` / `List`
> operation specs** (does `slice` return an owned copy or a borrowed view?), so it
> is called out before those specs are written. Feeds the ownership-model pass.

A **span** is a `(pointer, length)` view into memory something else owns —
substring, sub-slice, or tokenize **without allocating**. The motivating case is
right here in the repo: the [`route/` corpus parser](../../../tests/corpus_parked/route/Parser.ck) (parked under `tests/corpus_parked/` per `plan_actor_state.md`, owner ruling 2026-07-23)
allocates a fresh `String` for every literal and placeholder name; over spans it
would yield segments that **borrow slices of the original pattern**, parsing with
zero allocation.

The hard part is lifetime safety — a span must not outlive what it views. Two
mechanisms, lightest first:

- **Stack-only discipline (C# `Span<T>` as a `ref struct`).** The type may not be
  stored in a field, boxed, captured by a closure, sent, or returned past the
  owner's frame. That restriction *alone* gives memory-safe zero-copy views with
  **no borrow checker**. It mirrors the buffer's own rules ("not sendable, not a
  value, freeze/copy to persist"), so it is the natural fit.
- **Capability-tracked borrow.** If stack-only proves too restrictive, a span is a
  short-lived `box`-style borrow under the [capability lattice](capabilities.md) —
  more expressive, more machinery. Held in reserve.

Other precedents: Rust `&[T]` / `&str` (lifetime-checked), C++ `std::span`, Go
slices.

### The fork for `String` / `List`

This is the decision that must precede the string/list specs:

- **Owned-copy `slice`** — `s.slice(a, b) -> String or EmptyString` allocates a
  fresh string. Simple, no span machinery, but every slice in a hot loop churns
  the arena.
- **Span `slice`** — `s.slice(a, b) -> StrSpan` borrows, zero-copy, but the result
  is stack-only and must be `freeze`d/copied to persist.

Likely both: a borrowing `slice` for the parse-and-discard common case, plus an
explicit "materialize this span into an owned `String`/`List`" when it must
escape. The string/list specs name the exact surface once this locks.

## How this connects

- **[arenas.md](arenas.md)** — buffers allocate in the scratch arena; spans view
  arena (or buffer, or literal) memory.
- **[capabilities.md](capabilities.md)** — `freeze` is the `uniq → imm` move;
  spans are the borrow case the lattice must define.
- **[../../stdlib/type_buffer.md](../../stdlib/type_buffer.md)** — the locked
  buffer surface.
- **[../../stdlib/type_strings.md](../../stdlib/type_strings.md)** /
  **[../../stdlib/type_collections.md](../../stdlib/type_collections.md)** — the
  value types, whose `slice` shape this fork decides.

## Slices

[M3 — Buffers](M3-buffers.md) (arena-backed build + freeze; SSO) and
[M5 — Spans](M5-spans.md) (stack-only zero-copy views).
