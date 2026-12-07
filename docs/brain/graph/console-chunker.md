---
kind: idea
subjects: [effects-and-config, memory-layout, traits-and-guards]
named-by: user
born: 2026-12-07
session: b3a2dfd8-8edb-4e20-bd50-d138c4a8d989
---
# Text longer than the Console's 64 bytes goes out through a chunker that walks an immutable string 64 bytes at a time

The Console's operation takes a fixed size, 64 bytes. A longer text is not a reason to make the effect generic over
size: a chunker, a ring of 64 bytes, walks over the longer string and sends each chunk to the console in turn. The
effect stays fixed and bounded; the walking lives beside it.

String gets these span-like operations through a trait, as every type gets its behaviour. Chunking works over strings
that are not mutable: a chunk of an immutable string is a real view into its bytes, an offset and a length over memory
that cannot change. A `let mut` string is not allowed to be chunked.

## Edges
- relates-to -> provider-carries-its-mock
- relates-to -> size-is-type
- relates-to -> think-in-slices
- refines -> two-building-blocks
- relates-to -> no-heap
