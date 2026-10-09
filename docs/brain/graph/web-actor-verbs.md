# web-actor-verbs

A web actor uses web verbs instead of receive: fn get, put, post<BodyMessage>(b, r: Request), delete; JSON deserialized to a CkLang record first

- Kind: decision
- Phase: idea
- Named-by: user
- Born: 2026-10-07
- Session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94

## Edges
- part-of -> bounded-actors
- refines -> receive-ring-per-message
- refines -> our-json
