---
kind: idea
subjects: [actors]
named-by: user
born: 2026-10-07
session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94
---
# An actor is a keyword that desugars to traits and effects: a concurrent, encapsulating building block

An actor is a normal application, nothing fancy. It is the concurrent and encapsulating building block, and the `actor`
keyword only makes it easier to write: it desugars to the two building blocks, a type of its own that implements
traits, an Actor trait among them, and the effects it touches, a Message effect among them.

## Why
In the user's words: "yes, actors desugar. They are a concurrent and encapsulating building block. they use a keyword
to make it easier to write them."

## Edges
- part-of -> bounded-actors
- refines -> effects-injected
- refines -> two-building-blocks
- relates-to -> actor-desugars-to-record-impl
