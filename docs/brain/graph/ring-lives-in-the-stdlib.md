---
kind: information
subjects: [actors, stdlib]
named-by: claude
born: 2026-12-09
session: b946faf9-7b0e-4510-80ef-dad4698fcba8
---
# Ring, Mailbox and OrderedMailbox are pure CkLang in the stdlib; the compiler writes only the actor's shape and its await frames

The Supervisor is already CkLang: an effect in Actors.ck and its provider in RoundRobin.ck. Three data structures join
it, written once in the stdlib with mut parameters and generics, with no C#:

- `Ring<T, size: N>`: N slots of T, a write head and a read head. A write goes to the empty slot the write head points
  at, a read takes from the read head and clears its slot. A write to a full ring answers `RingFull`, as `append`
  answers `CollectionFull`, so a Ring is usable outside actors.
- `Mailbox`: a receive's calls, with its own rules: a send takes any free slot; a call paused at an await keeps its
  slot. A send to a full mailbox crashes the receiving actor, which the Supervisor restarts or stops.
- `OrderedMailbox`: a Mailbox that also keeps its calls in send order, the default.

A slot holds a `Call<M, F, R>`: the message, the frame of a call paused at an await, and the answer. The compiler keeps
only what it alone can know from the program: the record of the actor's fields with one mailbox per receive, each
field's declared value for reset, the frame type of each await point with pausing and resuming there, and the dispatch
over the actors the config lists.

## Why
Actors are syntactic sugar over traits and effects. Behaviour written as C# that builds HIR cannot be read, tested or
inspected as CkLang; behaviour in the stdlib can, and the desugaring stays thin. The user: "Ring, Mailbox,
OrderedMailbox are all pure CkLang", and a Mailbox "should contain the trait Ring but has its own implementation".

## Edges
- refines -> two-building-blocks
- refines -> actor-desugars-to-record-impl
- relates-to -> ring-keeps-send-order
- relates-to -> parameter-read-only
