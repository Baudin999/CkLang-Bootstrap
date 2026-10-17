---
kind: decision
phase: idea
subjects: [actors, effects-and-config]
named-by: user
born: 2026-10-07
session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94
---
# Actor configuration, instances and restart on crash per actor, lives in config.dev.ck beside the effect providers

## Edges
- refines -> crash-policy-configured
- refines -> spawn-count-round-robin
- refines -> effects-injected
- part-of -> bounded-actors
