# variants-called-through-type

Variants are called through their type, Option<Int>::None or ManyOption<Foo, Bar>::None, because both None types must not collide; n1 is not n2

- Kind: decision
- Phase: concrete
- Named-by: user
- Born: 2026-10-07
- Session: ab384fea-fc48-4840-b74b-d4abc9c5bf24

## Edges
- part-of -> unions-over-records
- built -> commit:c96ba4a6
