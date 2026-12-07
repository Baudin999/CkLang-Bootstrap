---
kind: information
subjects: [memory-layout]
named-by: claude
born: 2026-12-07
session: b3a2dfd8-8edb-4e20-bd50-d138c4a8d989
---
# A list or record const is one read-only object in static data

A module `const` that holds a list or a record lives once, in the program's read-only data, and every function that
reads it addresses that one object. No reader's frame holds a copy. A const that holds a number is its value: a read is
the value itself, and the proofs know it.

## Why
A const never changes, so one shared copy is safe. Its address is fixed when the program is built, as Law 1 asks of
every location, and a lookup table read by several functions costs no stack in any of them, which keeps the bounded
stack honest.

## Edges
- refines -> layout-heart
- refines -> think-in-slices
