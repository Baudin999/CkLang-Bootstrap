---
kind: decision
phase: idea
subjects: [tooling-and-tests, memory-layout]
named-by: user
born: 2026-10-06
session: 9b64293f-2c3c-4f11-93d1-341034c75201
---
# In high performance mode the compiler writes optimized source back to the file, reordering records, through AST nodes back to language

## Edges
- part-of -> high-performance-check
- because -> node-roundtrip
- refines -> node-roundtrip
