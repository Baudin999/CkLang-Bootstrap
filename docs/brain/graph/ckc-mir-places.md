---
kind: information
subjects: [memory-layout, compiler-pipeline]
named-by: agent
born: 2026-10-17
---
# MIR addresses a place as typed steps, a local then field, index and deref; LIR asks layout for offsets and picks the address mode

`p.y` in MIR is "field y of local p", not "the word at frame byte 40 + 8". `rows[i][j]` is two index steps. MIR holds no frame offsets and no address modes: where a local lives on the stack and how x86 writes an address are LIR's decisions. The lowering into LIR asks `layout` for each step's offset and stride and builds the address.

## Why
The user agreed: "typed steps in MIR". MIR passes such as inlining move locals around, and fixed byte positions would make every pass recompute them. x86 has room for one index per address, so an address-mode MIR refuses `rows[i][j]`; typed steps nest freely. An index step knows the list it indexes and its capacity, so the proofs pass reads the bound off the step. Layout stays the one owner of every offset and stride.

## Edges
- part-of -> ckc-four-representations
