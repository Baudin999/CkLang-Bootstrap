# plex-wire-format

Between servers of one build a message is its plex bytes plus a layout hash, because layouts are fixed at compile time; MessagePack-like across versions

- Kind: decision
- Phase: concept
- Named-by: user
- Born: 2026-10-07
- Session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94

## Edges
- refines -> mailbox-memcopy
- refines -> plex-is-offset
