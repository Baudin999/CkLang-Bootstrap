---
kind: information
subjects: [actors, stdlib]
named-by: claude
born: 2026-12-09
session: b946faf9-7b0e-4510-80ef-dad4698fcba8
---
# An actor's behaviour lives in CkLang: a generic Ring in the stdlib; the compiler writes only the actor's shape and its await frames

The Supervisor is already CkLang: an effect in Actors.ck and its provider in RoundRobin.ck. The ring joins it: one
generic `Ring<M, N>` type in the stdlib holds everything an actor does with its mailbox, post, the send-order queue,
starting and ending a call, freeing a slot, taking an answer and flushing. Its frame type is a type parameter.

The compiler keeps only what it alone can know from the program: the record of the actor's fields, one ring per
receive, the dispatch over the actors the config lists, and the frame type of each await point, which comes from the
liveness of the user's code, together with pausing and resuming at those points.

## Why
Actors are syntactic sugar over traits and effects. Behaviour written as C# that builds HIR cannot be read, tested or
inspected as CkLang; behaviour in the stdlib can, and the desugaring stays thin.

## Edges
- refines -> two-building-blocks
- refines -> actor-desugars-to-record-impl
- relates-to -> ring-keeps-send-order
