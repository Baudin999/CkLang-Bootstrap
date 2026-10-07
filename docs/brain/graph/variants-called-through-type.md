# variants-called-through-type

Variants are not called directly so both None types do not collide: Option<Int>::None, ManyOption<Foo, Bar>::None; n1 is not n2

- Kind: decision
- Named-by: user
- Born: 2026-10-07
- Session: ab384fea-fc48-4840-b74b-d4abc9c5bf24

## Edges
- part-of -> unions-over-records
- built -> commit:c96ba4a6
