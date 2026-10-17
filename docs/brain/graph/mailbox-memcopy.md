---
kind: decision
phase: concept
subjects: [actors, memory-layout]
named-by: user
born: 2026-10-07
session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94
---
# A message into a MailBox is a memcopy, no serializer

## Why
Both sides share one compiled plex layout; web actors use JSON.

## Edges
- part-of -> bounded-actors
- refines -> layout-heart
- refines -> actors-never-share-lines
