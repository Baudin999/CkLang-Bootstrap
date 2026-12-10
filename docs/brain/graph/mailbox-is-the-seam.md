---
kind: information
subjects: [actors, stdlib]
named-by: user
born: 2026-12-10
session: d02d303f-556e-4d58-be02-70e623dfaecf
---
# The mailbox is the seam: the Supervisor calls an actor's mailbox, and a full mailbox answers the Supervisor, which crashes the actor

The Supervisor holds every actor's reference: the offset of its memory, so it can reach each of its mailboxes, one per
receive. A send goes through the Supervisor, which calls the mailbox. The mailbox memcopies the message into an open
slot. When it has no open slot it says so to the Supervisor, and the Supervisor crashes the actor. The mailbox owns
the slots; the Supervisor owns what happens to the actor.

Round robin means choosing among the instances of one actor type, not cycling over every mailbox in the program.

## Why
Every message passes through the Supervisor, so the Supervisor can guarantee observability. In the user's words:
"the mailbox IS that seam, the supervisor calls the mailbox and it memcopies the message into an open slot".

## Edges
- refines -> supervisor-registers-finds
- relates-to -> actors-are-failure-boundaries
- relates-to -> spawn-count-round-robin
- relates-to -> mailbox-memcopy
- relates-to -> ring-lives-in-the-stdlib
- part-of -> bounded-actors
