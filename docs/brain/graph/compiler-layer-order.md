# compiler-layer-order

The compiler splits into layers foundation, lexer, parser, checker, ir, lowering, emitters, driver, each naming only the layers before it; the root holds no code

- Kind: decision
- Phase: idea
- Named-by: agent
- Born: 2026-10-06

## Edges
- built -> commit:e7884fbf
- built -> commit:25866ddd
- supersedes -> compiler-layout
- part-of -> cklang-compiler
