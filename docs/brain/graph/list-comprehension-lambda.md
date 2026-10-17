---
kind: decision
phase: idea
subjects: [mutation-and-lists, syntax]
named-by: user
born: 2026-10-06
session: 9b64293f-2c3c-4f11-93d1-341034c75201
---
# We write list comprehension in lambda syntax: [for n in l => { n * 2 }]; the braces optional, there for a bigger body

## Edges
- built -> commit:b830d073
- refines -> no-append-to-iterated
