# ckc-string-literal-fill

A string literal lowers through the list literal's one Fill, because the checker types String<N> as List<byte, N> and decodes its bytes

- Kind: decision
- Phase: concrete
- Named-by: agent
- Born: 2026-10-17

## Edges
- built -> commit:31c956ff
- part-of -> ckc-four-representations
- refines -> string-is-list
