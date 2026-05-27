# M3 — Buffers

| | |
|---|---|
| **Pillar** | [buffers-and-spans.md](buffers-and-spans.md#buffers--the-build-path-locked) |
| **Status** | ⬜ not started (contract locked: [type_buffer.md](../../stdlib/type_buffer.md)) |
| **Depends on** | [M1 — Arena substrate](M1-arena-substrate.md) (for arena backing) + front-end buffer types |
| **Co-lands with** | the front-end slice that lands the `Buffer<T>` / `StringBuf` types |
| **Global slice #** | assigned at landing |

The build path: `Buffer<T>` and `StringBuf`, arena-backed, with a zero-copy
`freeze`. The surface and semantics are **locked** in
[stdlib/type_buffer.md](../../stdlib/type_buffer.md); this slice implements them.
Part of the [memory-model cascade](README.md#the-slice-cascade).

## Goal

`Buffer<T>` / `StringBuf` allocate their backing block in the scratch arena
([arenas.md](arenas.md)); `push` bumps within it; `freeze` hands the block to the
immutable result **in place** (no copy, no second allocation) by flipping its
capability `uniq → imm` ([capabilities.md](capabilities.md)).

## Gating fixture

A `StringBuf` build-and-`freeze` test produces the expected `String or
EmptyString`, and the freeze performs **no additional allocation** (the result
adopts the buffer's block). The empty-buffer freeze yields `EmptyString`.

## Mechanism status

Contract design-locked ([type_buffer.md](../../stdlib/type_buffer.md)): two types,
uniform `new`/`push`/`len`/`freeze`, write-only, `let mut`-marked, not sendable.
This slice can land the *runtime behavior* of freeze-as-move (and a runtime
use-after-freeze panic) before the *static* guarantee, which is
[M4](M4-ownership-checker.md)'s job.

## Pre-floor fallback

Buffers are usable in the pure-executor era ([R1–R7](../runtime/README.md)) backed
by the host allocator; the arena backing is the M1-era refinement. So M3 is not
hard-gated on M1 for a first cut — only for the zero-copy/arena guarantees.

## Scope

- **In:** arena-backed `Buffer<T>` / `StringBuf`; `push` / `push_all` / `push_str`;
  in-place `freeze`; the small-buffer (inline) optimization
  ([buffers-and-spans.md](buffers-and-spans.md#proposed-small-buffer-optimization))
  — included as *proposed* perf, invisible to the surface, not part of the locked
  contract, so it does not gate this slice's design-locked status.
- **Out:** the static use-after-`freeze` check ([M4](M4-ownership-checker.md));
  spans ([M5](M5-spans.md)); `BytesBuf` (deferred with `Bytes`).

## Open questions / to refine

- Small-buffer inline threshold (perf, invisible to the surface).
- Whether `freeze`'s in-place adoption needs anything from M1's growth strategy
  (chained blocks complicate "adopt the block").
