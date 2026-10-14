# collect-filter-reference

HirCollect.Filter refers to the if inside its loop body, not a child, because the loop variable is in scope only there

- Kind: decision
- Phase: concrete
- Named-by: agent
- Born: 2026-10-14

## Edges
- built -> commit:e6f9c0d3
- part-of -> hir-desugar-builder-only
