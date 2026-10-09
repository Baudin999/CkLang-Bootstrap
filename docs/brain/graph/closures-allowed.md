# closures-allowed

Closures are allowed: a lambda reads its surrounding scope read-only by place, because wrapping specializes the callee, so no closure object exists

- Kind: decision
- Phase: concrete
- Named-by: user
- Born: 2026-10-07
- Session: ab384fea-fc48-4840-b74b-d4abc9c5bf24

## Edges
- part-of -> lambda-syntax
- built -> commit:eed20c2f
