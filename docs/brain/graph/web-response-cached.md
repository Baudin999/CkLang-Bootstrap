---
kind: decision
phase: idea
subjects: [actors]
named-by: user
born: 2026-10-07
session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94
---
# A web verb creates its mutable response with r.createResponse<T>(HttpStatusCode::Ok, ...) and sends it with response.send; the frame keeps r across an await

## Edges
- refines -> web-actor-verbs
