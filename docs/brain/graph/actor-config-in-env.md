# actor-config-in-env

config.dev.ck holds actors: { Tally: { instances: 1, restartOnCrash: true } } beside the effect providers

- Kind: decision
- Named-by: user
- Born: 2026-10-07
- Session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94

## Edges
- refines -> crash-policy-configured
- refines -> spawn-count-round-robin
- refines -> effects-injected
- part-of -> bounded-actors
