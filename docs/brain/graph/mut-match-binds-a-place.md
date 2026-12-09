---
kind: idea
subjects: [mutation-and-lists, actors]
named-by: claude
born: 2026-12-09
session: b946faf9-7b0e-4510-80ef-dad4698fcba8
---
# mut match xs[i] binds a filled list slot as a place; a plain match copies, as a plain for does

`mut match mail[head] { Some(slot) => { ... }, None => { ... } }` binds the filled slot itself, so a write to `slot` or
its fields changes `mail[head]`, with no copy and in one step. A plain `match` on `xs[i]` keeps answering a copy. It is
the one-slot form of `mut for`, with its rules: only a list the block may write, and the arms write the list by no
other path. Decided by the open agent while the user was away, so the actor ring reaches its head without walking.

## Edges
- refines -> mut-for-element-in-place
- relates-to -> list-model
- relates-to -> ring-keeps-send-order
