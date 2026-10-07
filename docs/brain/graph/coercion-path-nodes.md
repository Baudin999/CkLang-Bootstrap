# coercion-path-nodes

the parser splits :: into CoercionExpression x::<T> and PathExpression of PathSegments with per-name type args; the name-resolution guess is deleted

- Kind: decision
- Named-by: agent
- Born: 2026-10-06

## Edges
- built -> commit:8ca1d38c
- refines -> turbofish-is-coercion
