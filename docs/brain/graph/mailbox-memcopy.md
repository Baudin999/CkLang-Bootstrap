# mailbox-memcopy

Messages into a MailBox are a memcopy: types and plex are known, no serialize; between servers a proprietary serializer; web actors use JSON

- Kind: decision
- Phase: idea
- Named-by: user
- Born: 2026-10-07
- Session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94

## Edges
- part-of -> bounded-actors
- refines -> layout-heart
- refines -> actors-never-share-lines
