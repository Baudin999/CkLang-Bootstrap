---
kind: idea
subjects: [actors]
named-by: user
born: 2026-10-07
session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94
---
# A receive may take sender: Actor; sender.send(m) goes straight to that instance, skipping round robin

A receive may take `sender: Actor`. `sender.send(m)` sends to the instance that sent the message, skipping round
robin. To go round robin over a type, a program names the type: `Supervisor::send<Ping>(m)`.

`sender` is typed `Actor`, not one actor type. The compiler works out which actor types can send to the receive and
refuses `sender.send(m)` unless every one of them has a receive for m's type. A send to a receive that takes `sender`
from outside any actor's turn, such as from main, is refused: main has no sender instance.

## Why
The user wants answering the sender simple. "sender: Actor if that's possible" keeps a receive open to every actor
that sends to it, and the compile-time check keeps every send checked. On main: "actors need an entry point and main
can only call that entry point".

## Edges
- refines -> spawn-count-round-robin
- part-of -> bounded-actors
- relates-to -> instances-crash-when-all-full
