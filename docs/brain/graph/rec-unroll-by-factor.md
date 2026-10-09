# rec-unroll-by-factor

rec<N> keeps N data frames; the code is unrolled K times to fit the instruction cache: ordinary loop unrolling by a factor applied to recursion

- Kind: decision
- Phase: idea
- Named-by: claude
- Born: 2026-10-07
- Session: ab384fea-fc48-4840-b74b-d4abc9c5bf24

## Edges
- part-of -> recursion-allowed
- refines -> proof-engine-unrolls
