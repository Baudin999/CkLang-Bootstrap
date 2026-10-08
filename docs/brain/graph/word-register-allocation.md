# word-register-allocation

Allocation gives a slot a register when its function calls nothing and every use is whole-width, because then no save convention is needed

- Kind: decision
- Phase: concrete
- Named-by: agent
- Born: 2026-10-08

## Edges
- built -> commit:82e66576
- built -> commit:19bf04ee
- implements -> register-law
