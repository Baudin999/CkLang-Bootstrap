# constants-are-immediates

Lowering decides a constant is an operand the instruction carries, because the emitter would otherwise need a def-use scan to undo slots

- Kind: decision
- Phase: concrete
- Named-by: agent
- Born: 2026-10-08

## Edges
- built -> commit:37784c48
- serves -> wheel-sieve-55k
