# ckc-calling-convention

Scalars pass in registers, aggregates by pointer, results into a caller slot, callee saves clobbers, because frames stay exact and the call tree provable

- Kind: decision
- Phase: concrete
- Named-by: user
- Born: 2026-10-16
- Session: 7748bca2-21bc-41ee-973b-22f955d6e25b

## Edges
- part-of -> ckc-mir-frames
- built -> commit:0f263c65
