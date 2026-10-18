---
kind: idea
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-06
---
# The compiler splits into layers foundation, lexer, parser, checker, ir, lowering, emitters, driver, each naming only the layers before it; the root holds no code

## Edges
- supersedes -> compiler-layout
- part-of -> cklang-compiler
