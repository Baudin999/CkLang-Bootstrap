# pending-requests-table

A call pauses with await and frames, not a manual Hash<RequestId, Request, 100> per actor, because that becomes a mess 10 to 100 hops deep

- Kind: decision
- Phase: concept
- Named-by: user
- Born: 2026-10-07
- Session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94

## Edges
- refines -> web-response-cached
- refines -> reply-to-sender
- questions -> await-frames
