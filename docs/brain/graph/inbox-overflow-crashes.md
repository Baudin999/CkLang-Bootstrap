---
kind: idea
subjects: [actors]
named-by: user
born: 2026-10-07
session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94
---
# If a receive's slots overflow, the receiving actor crashes hard: when an actor stalls everything stalls, when it crashes nothing happens

A send that finds no free slot in the receive's ring crashes the receiver, not the sender. The receiver is restarted by
default, with fresh values, as its crash policy in config says, and the restart follows the pipeline flush rules.

## Edges
- part-of -> bounded-actors
- part-of -> actors-are-failure-boundaries
