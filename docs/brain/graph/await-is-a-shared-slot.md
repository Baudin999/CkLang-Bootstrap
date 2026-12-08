---
kind: idea
subjects: [actors, memory-layout]
named-by: user
born: 2026-12-08
session: b946faf9-7b0e-4510-80ef-dad4698fcba8
---
# Awaiting is a shared slot: the return of an awaited function fills it, and when it is filled the call continues

In the user's words: "for me awaiting is a shared slot, when it's filled, we continue. The return from an awaited
function is a shared slot. When that's filled, we continue."

The awaiting call stays paused in its ring slot, its locals and its await point part of that slot's plex. The awaited
receive answers by writing its return value into the one slot both share. The scheduler sees the slot filled and
continues the paused call from its await point. No futures, no callbacks, nothing shared beyond that one slot, which
is written once. It is the single-assignment dataflow variable of Oz and Id, with the frame already living in the
ring slot instead of on a stack that unwinds.

## Edges
- refines -> await-frames
- refines -> mailbox-ring-is-frames
- part-of -> bounded-actors
- relates-to -> receive-ring-per-message
