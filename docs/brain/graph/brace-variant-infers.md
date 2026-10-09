# brace-variant-infers

ManyOption::Some { a: x, b: y, c: 3 } infers its type arguments from its fields, first generation, like Option::Some(5)

- Kind: decision
- Phase: idea
- Named-by: claude
- Born: 2026-10-07
- Session: ab384fea-fc48-4840-b74b-d4abc9c5bf24

## Edges
- refines -> inference-generations
- built -> commit:94527e32
