---
kind: decision
phase: idea
subjects: [actors]
named-by: user
born: 2026-10-07
session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94
---
# A receive may take sender: Actor; sender::SendMessage(n + 1) goes direct to that instance, skipping round robin; SendMessage<sender.Type> forces round robin

## Edges
- part-of -> bounded-actors
- refines -> spawn-count-round-robin
