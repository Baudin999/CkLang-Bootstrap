# variant-construction

We construct a variant through its type: Option<Int>::Some(5) as one-value shorthand, ManyOption<Foo, Bar>::Some { a: x, b: y, c: 3 } as explicit record

- Kind: decision
- Phase: idea
- Named-by: user
- Born: 2026-10-07
- Session: ab384fea-fc48-4840-b74b-d4abc9c5bf24

## Edges
- part-of -> unions-over-records
- built -> commit:c96ba4a6
