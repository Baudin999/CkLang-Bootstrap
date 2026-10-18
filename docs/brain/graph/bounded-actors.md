---
kind: decision
phase: idea
subjects: [actors]
named-by: user
born: 2026-10-06
session: 9b64293f-2c3c-4f11-93d1-341034c75201
---
# All true work runs in actors; bounded mailboxes, messages resolved serially; parallel means spinning up new actors

The idea comes from the ways of a CPU: we reserve 32 plexes for 32 calls; they don't interfere and reset when done.

When an actor stalls, everything stalls. When an actor crashes, nothing happens; that's why overflow is a deliberate hard crash. A crash should feel like cache misses and lost CPU cycles, a pipeline flush: waiting actors clean up the lost ticks.

Actors are our concurrency mechanism. Too much ceremony is a no; if people don't like it they split it; the answer is usually more actors.

## Edges
- part-of -> four-pillars
