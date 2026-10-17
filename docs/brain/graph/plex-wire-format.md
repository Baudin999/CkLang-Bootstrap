---
kind: decision
phase: concept
subjects: [memory-layout, actors]
named-by: user
born: 2026-10-07
session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94
---
# Between servers of one build a message is its plex bytes plus a layout hash

## Why
Layouts are fixed at compile time; MessagePack-like across versions.

## Edges
- refines -> mailbox-memcopy
- refines -> plex-is-offset
