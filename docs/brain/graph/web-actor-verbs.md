---
kind: decision
phase: idea
subjects: [actors]
named-by: user
born: 2026-10-07
session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94
---
# A web actor uses web verbs instead of receive: fn get, put, post<BodyMessage>(b, r: Request), delete; JSON deserialized to a CkLang record first

## Edges
- part-of -> bounded-actors
- refines -> receive-ring-per-message
- refines -> our-json
