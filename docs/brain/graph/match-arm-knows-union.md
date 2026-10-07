# match-arm-knows-union

When we match, we pattern match on the record: None => 0, Some { a, b, c } => c; the arm knows the union

- Kind: decision
- Named-by: user
- Born: 2026-10-07
- Session: ab384fea-fc48-4840-b74b-d4abc9c5bf24

## Edges
- part-of -> unions-over-records
- built -> commit:3d2da475
