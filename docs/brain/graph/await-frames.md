---
kind: decision
phase: idea
subjects: [actors, memory-layout]
named-by: user
born: 2026-10-07
session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94
---
# let count = await Supervisor::SendMessage<CounterStore>(m) pauses the call in its slot; let statements inside receive are part of its frame

## Edges
- part-of -> bounded-actors
- refines -> receive-ring-per-message
- refines -> run-to-completion
- refines -> personal:actors-are-a-cpu
