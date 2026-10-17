---
kind: decision
phase: idea
subjects: [actors]
named-by: user
born: 2026-10-07
session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94
---
# The counter example is the actor spec: 20 stateless CounterReceivers awaiting one CounterStore; the store knows nothing about the web

## Edges
- part-of -> bounded-actors
- built -> file:docs/brain/examples/actor_counter.cktest
- refines -> await-frames
