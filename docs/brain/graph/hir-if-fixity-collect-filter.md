# hir-if-fixity-collect-filter

HirIf carries its operator's fixity and HirCollect builds its own filtered body, because the resolver guessed infix and filter and body could disagree

- Kind: decision
- Phase: concrete
- Named-by: agent
- Born: 2026-10-14

## Edges
- built -> commit:942789b4
- part-of -> hir-desugar-builder-only
