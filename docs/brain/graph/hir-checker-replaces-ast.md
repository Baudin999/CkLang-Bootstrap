# hir-checker-replaces-ast

The checker reads only the HIR; the AST checker, NodeTables and agreement leg are deleted, because the owner would rather break things than keep duplicates

- Kind: decision
- Phase: concrete
- Named-by: agent
- Born: 2026-10-14

## Edges
- built -> commit:a1c67fa2
- part-of -> ckc-four-representations
- part-of -> replace-not-beside
