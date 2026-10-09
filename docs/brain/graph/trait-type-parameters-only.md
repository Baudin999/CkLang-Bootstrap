# trait-type-parameters-only

A trait as a type holds in parameters only; let x: Foo or a field f: Foo is refused, because it needs a vtable

- Kind: decision
- Phase: concept
- Named-by: user
- Born: 2026-10-08
- Session: d0aa84a3-94e9-408e-bb47-d0d2d65b561a

## Edges
- part-of -> generics-is
- refines -> guards-without-vtable
