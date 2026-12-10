---
kind: information
subjects: [actors]
named-by: claude
born: 2026-12-10
session: d02d303f-556e-4d58-be02-70e623dfaecf
---
# An actor type names a reference to one of its instances, never its state

A value of an actor type `Ping` is a reference to one running instance of Ping. Under it lies the Supervisor's own
reference: the actor's number and the offset of the instance's memory, which layout computes at build. Only the
Supervisor's table of instances and a receive's `sender` produce one. Code may take a `Ping` as a parameter, but never
builds one or reaches inside it; the checker refuses both. The record of an instance's fields, mailboxes and marks has
a name of its own that no source writes. A method of `Actor<A>` takes the instance as `A`, so `sender.send(m)` posts to
that one instance.

## Why
An actor is an isolation boundary: nobody holds its state, so the only value of an actor is a reference to it. A copy
of the state would reach no instance, and a reference only the Supervisor makes cannot be forged, so no run-time check
is needed. The user agreed: "sure".

## Edges
- refines -> mailbox-is-the-seam
- refines -> actors-are-failure-boundaries
- relates-to -> sender-handle
- relates-to -> instances-crash-when-all-full
- part-of -> bounded-actors
