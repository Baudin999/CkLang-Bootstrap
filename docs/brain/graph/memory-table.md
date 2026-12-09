---
kind: information
subjects: [tooling-and-tests, memory-layout]
named-by: user
born: 2026-12-09
session: 4040f9c0-16bd-47e8-94d1-29adb8832f0d
---
# ckc memory prints a table for people; the cktests check the one-line form

`ckc memory` prints each entry as a header, `Reading   48 bytes, align 8`, then one row per slot: offset, name, type,
size. Padding, between slots and at the tail, is a row of its own. Nested slots, a record inside a record, a list's
bits and items, a data type's tag and variants, are indented under their parent. The book shows the table.

A cktest's `memory` lines keep the one-line form, `Reading  size 48  align 8  count Int as i64 @0, ...`. Both are
renderings of the one MemoryMap, as `--html` is, so they cannot disagree.

## Why
The line crammed every slot after the header and hid padding in the gaps between offsets: unreadable for people. One
line per type keeps hundreds of cktests readable as a diff, so the tests keep it.

## Edges
- refines -> ckc-memory
- refines -> memory-shows-every-slot
