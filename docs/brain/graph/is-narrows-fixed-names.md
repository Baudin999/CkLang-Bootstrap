# is-narrows-fixed-names

Only a parameter or a let without mut narrows on is; a let mut may change inside the block, so narrowing it is unsound

- Kind: decision
- Phase: idea
- Named-by: agent
- Born: 2026-10-08

## Edges
- built -> commit:d3636c0d
- refines -> if-is-narrows
