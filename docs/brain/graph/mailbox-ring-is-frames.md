---
kind: decision
phase: idea
subjects: [actors, memory-layout]
named-by: user
born: 2026-10-07
session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94
---
# We make the ring and the frames the same slots: a full mailbox means N calls busy, waiting to start or on an await

## Edges
- refines -> await-frames
- refines -> inbox-overflow-crashes
