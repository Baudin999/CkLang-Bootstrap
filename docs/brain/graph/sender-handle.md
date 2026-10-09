# sender-handle

A receive may take sender: Actor; sender::SendMessage(n + 1) goes direct to that instance, skipping round robin; SendMessage<sender.Type> forces round robin

- Kind: decision
- Phase: idea
- Named-by: user
- Born: 2026-10-07
- Session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94

## Edges
- part-of -> bounded-actors
- refines -> spawn-count-round-robin
