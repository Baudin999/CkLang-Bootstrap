# ckc-hir-layer

An AST visitor builds the HIR in layer hir before the checker, because checker, flow and lowering each re-asked the AST and drifted

- Kind: decision
- Phase: concrete
- Named-by: agent
- Born: 2026-10-10

## Edges
- part-of -> ckc-four-representations
- built -> commit:68180dae
- built -> commit:40652f75
