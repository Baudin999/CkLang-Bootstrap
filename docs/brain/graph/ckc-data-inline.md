---
kind: decision
phase: concrete
subjects: [data-and-patterns, memory-layout]
named-by: agent
born: 2026-10-17
---
# A data value is tag then payload; is loads the tag, a narrowed field reads the payload

## Why
Layout owns tag and payload offsets.

## Edges
- built -> commit:061cd9ec
- part-of -> ckc-four-representations
