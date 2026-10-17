---
kind: decision
phase: concept
subjects: [actors]
named-by: user
born: 2026-10-07
session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94
---
# A call pauses with await and frames, not a manual Hash<RequestId, Request, 100> per actor

## Why
That becomes a mess 10 to 100 hops deep.

## Edges
- refines -> web-response-cached
- refines -> reply-to-sender
- questions -> await-frames
