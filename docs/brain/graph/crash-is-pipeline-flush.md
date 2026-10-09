# crash-is-pipeline-flush

A crash is a pipeline flush: the running call answers 503, calls paused at an await are flushed, waiting messages replay on the fresh actor

- Kind: decision
- Phase: idea
- Named-by: user
- Born: 2026-10-07
- Session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94

## Edges
- part-of -> bounded-actors
- refines -> crash-policy-configured
- refines -> inbox-overflow-crashes
