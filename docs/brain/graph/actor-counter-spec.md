# actor-counter-spec

The counter example is the actor spec: 20 stateless CounterReceivers awaiting one CounterStore; the store knows nothing about the web

- Kind: decision
- Phase: idea
- Named-by: user
- Born: 2026-10-07
- Session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94

## Edges
- part-of -> bounded-actors
- built -> file:docs/brain/examples/actor_counter.cktest
- refines -> more-actors
- refines -> await-frames
- refines -> no-reply-plumbing
