---
kind: information
subjects: [actors, memory-layout]
named-by: claude
born: 2026-12-09
session: b946faf9-7b0e-4510-80ef-dad4698fcba8
---
# A ring starts its calls in the order they were sent, through a queue over its slots, because a paused call holds its slot

A send takes the first free slot of the receive's ring. Slots free up out of order, because a call paused at an await keeps
its locals and await point in its own slot until its answer comes. So slot order is not arrival order, and the ring keeps a
queue: a head and a tail on the actor and a next in each slot. A turn first goes on with the paused calls whose answer is
filled, then starts the calls sent before the turn, oldest first. A ring of one slot needs no queue.

Today a turn reaches the head's slot by walking the ring, which costs N steps per start and N squared per turn, because
reading mail[head] gives a copy, not the slot itself as a place to write into. The fix is that place form in the language,
binding a filled list slot as a place in a match on xs[i]; then a turn costs N.

We weighed freeing a slot when its call starts, keeping paused frames in a pool of their own. We kept the ring as the frames:
one bounded thing, full means N calls busy, instead of two things that can each be full.

## Why
Messages from one sender must never overtake each other; a newer message that runs before an older one is a bug nobody can
see in the code that sends them.

## Edges
- refines -> mailbox-ring-is-frames
- refines -> receive-ring-per-message
- relates-to -> list-model
