---
kind: decision
phase: idea
subjects: [calls-and-lambdas, memory-layout]
named-by: agent
born: 2026-10-06
---
# A scalar result returns in %rax into the caller's word; only record and list results bind by place and key the specialization

## Edges
- built -> commit:8e57cbd8
