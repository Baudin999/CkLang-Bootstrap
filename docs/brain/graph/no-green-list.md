---
kind: decision
phase: idea
subjects: [tooling-and-tests]
named-by: agent
born: 2026-10-06
---
# gate runs every tests/cktest/**/*.cktest; every file must pass; a failing test belongs in cktest_parked

## Edges
- built -> commit:8292a3b9
