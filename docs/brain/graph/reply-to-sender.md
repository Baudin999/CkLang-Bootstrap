---
kind: decision
phase: idea
subjects: [actors]
named-by: user
born: 2026-10-07
session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94
---
# A receive's return value is its answer: let count = await Supervisor::SendMessage<CounterStore>(m); a receive returning Unit is fire-and-forget

## Edges
- part-of -> bounded-actors
- refines -> await-frames
