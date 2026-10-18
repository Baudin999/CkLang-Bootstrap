---
kind: information
subjects: [proofs-and-safety]
named-by: agent
born: 2026-10-08
---
# A loop counter's add carries no overflow check after a counter-below-bound test

## Why
Only the loop writes it; the bound check stays.

## Edges
- serves -> wheel-sieve-55k
