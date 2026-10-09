# web-response-cached

A web verb creates its mutable response with r.createResponse<T>(HttpStatusCode::Ok, ...) and sends it with response.send; the frame keeps r across an await

- Kind: decision
- Phase: idea
- Named-by: user
- Born: 2026-10-07
- Session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94

## Edges
- refines -> web-actor-verbs
