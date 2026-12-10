---
kind: information
subjects: [actors, effects-and-config]
named-by: user
born: 2026-12-10
session: d02d303f-556e-4d58-be02-70e623dfaecf
---
# A send to an actor type skips full instances and crashes only when every instance is full

The config names an actor's instances as `Counter { instances: 3 }`; a bare `Counter` is one instance. A send to an
actor type goes round robin over its instances. When the instance whose turn it is has a full mailbox, the send goes
to the next one. Only when every instance is full does the Supervisor crash one: the instance whose turn it was. The
message that did not fit is not delivered. The restart keeps the mailbox: the fields reset and the waiting messages
run on the fresh fields, as for a single instance.

A send through `sender`, straight to one instance, has nowhere else to go: a full mailbox crashes that instance.

## Why
In the user's words: "IF we have multiple actors of the same type, AND we do round robin, we should be sure that if
one is full, all are full, so crashing is the correct option. BUT we have multiple concurrent actors of the same type,
we should NOT crash untill all are full." The mail already queued is work accepted; the crash is the signal, and only
the message that did not fit is lost.

## Edges
- refines -> spawn-count-round-robin
- refines -> mailbox-is-the-seam
- relates-to -> sender-handle
- relates-to -> actors-list-by-type
- part-of -> bounded-actors
