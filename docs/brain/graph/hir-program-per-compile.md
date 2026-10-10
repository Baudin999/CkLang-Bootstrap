# hir-program-per-compile

Each compile builds one HirProgram of stdlib and project, because a shared stdlib HIR would leak slots between tests

- Kind: decision
- Phase: concrete
- Named-by: agent
- Born: 2026-10-10

## Edges
- part-of -> ckc-hir-layer
- built -> commit:37676dc4
