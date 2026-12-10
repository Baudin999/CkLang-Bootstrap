---
kind: idea
subjects: [actors]
named-by: user
born: 2026-10-07
session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94
---
# A receive may take sender: Actor; sender.send(m) goes straight to that instance, skipping round robin

A receive may take `sender: Actor`: the trait as a parameter's type, as trait-type-parameters-only allows. `sender.send(m)`
sends to the instance that sent the message, skipping round robin. To go round robin over a type, a program names the
type: `Supervisor::send<Ping>(m)`.

The compiler works out which actor types can send to the receive, a closed set, and specialises the receive once per
sender type; the call in the mailbox records which. There is no vtable. Inside each specialisation the sender has its
exact type, and `sender.send(m)` is refused unless every type in the set has a receive for m's type. A send to a
receive that takes `sender` from outside any actor's turn, such as from main, is refused: main has no sender instance.

## Why
The user wants answering the sender simple and open to every actor that sends to the receive, with every send checked
at compile time. In his words: "a trait is a type, so we can add that trait as a type". On main: "actors need an entry
point and main can only call that entry point".

## Edges
- refines -> spawn-count-round-robin
- part-of -> bounded-actors
- relates-to -> instances-crash-when-all-full
- relates-to -> trait-type-parameters-only
- relates-to -> receiver-exact-by-design
