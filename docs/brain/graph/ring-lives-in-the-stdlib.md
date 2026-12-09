---
kind: information
subjects: [actors, stdlib]
named-by: claude
born: 2026-12-09
session: b946faf9-7b0e-4510-80ef-dad4698fcba8
---
# Ring and the mailboxes are pure CkLang in the stdlib; the compiler writes only the actor's shape and its await frames

The Supervisor is already CkLang: an effect in Actors.ck and its provider in RoundRobin.ck. The data structures an
actor's mail lives in join it, written once in the stdlib with mut parameters and generics, with no C#:

- `Ring<T, size: N>`: N slots of T, a write head and a read head. A write goes to the empty slot the write head points
  at, a read takes from the read head and clears its slot. A write to a full ring answers `RingFull`, as `append`
  answers `CollectionFull`, so a Ring is usable outside actors.
- The mailboxes a receive's calls live in, as ring-keeps-send-order says. A send to a full mailbox crashes the
  receiving actor, which the Supervisor restarts or stops.

A slot holds a `Call<M, F, R>`: the message, the frame of a call paused at an await, and the answer. The compiler keeps
only what it alone can know from the program: the record of the actor's fields with one mailbox per receive, each
field's declared value for reset, the frame type of each await point with pausing and resuming there, and the dispatch
over the actors the config lists.

## Why
Actors are syntactic sugar over traits and effects. Behaviour written as C# that builds HIR cannot be read, tested or
inspected as CkLang; behaviour in the stdlib can, and the desugaring stays thin. The user: "Ring, Mailbox,
OrderedMailbox are all pure CkLang".

## Edges
- refines -> two-building-blocks
- refines -> actor-desugars-to-record-impl
- relates-to -> ring-keeps-send-order
- relates-to -> parameter-read-only
