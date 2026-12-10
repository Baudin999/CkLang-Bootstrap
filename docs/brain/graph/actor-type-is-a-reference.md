---
kind: information
subjects: [actors]
named-by: claude
born: 2026-12-10
session: d02d303f-556e-4d58-be02-70e623dfaecf
---
# An actor type names a reference to one of its instances, never its state

A value of an actor type `Ping` is a reference to one running instance of Ping. Under it lies the Supervisor's
reference, `Instance`: the actor's number and the offset of the instance's memory, which layout computes at build. The
Supervisor's table of instances and a receive's `sender` hand them out. Code may take a `Ping` as a parameter; the
checker refuses converting into one with `::<Ping>` and reading a field through one. The record of an instance's
fields, mailboxes and marks has a name of its own that no source writes. A method of `Actor<A>` takes the instance as
`A`, so `sender.send(m)` posts to that one instance.

`Instance` is public in Actors' header, and so is `Actor<A>::of(instance: Instance) -> A`, which the stdlib needs to
turn a ticket's Instance back into a reference. So a program can forge a reference to any offset, and nothing checks it
at run time. The user accepts this for now: it closes when the language has a namespace scope. A ticket that carries
the reference itself, so `of` can go, is the option then.

## Why
An actor is an isolation boundary: nobody holds its state, so the only value of an actor is a reference to it. A copy
of the state would reach no instance. On the forgery, the stdlib is nothing special, in the user's words: "if it's a
public function there, it's a public function everywhere", and on the gap: "we will address it later when we have
namespace scope ... I accept that it's horrible".

## Edges
- refines -> mailbox-is-the-seam
- refines -> actors-are-failure-boundaries
- relates-to -> sender-handle
- relates-to -> instances-crash-when-all-full
- part-of -> bounded-actors
