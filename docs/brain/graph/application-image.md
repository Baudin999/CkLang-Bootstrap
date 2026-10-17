---
kind: decision
phase: idea
subjects: [memory-layout]
named-by: agent
born: 2026-10-06
---
# every local and temporary at a static offset in one ck_image .bss symbol, regions placed by layout, no stack frames

## Edges
- built -> commit:445093da
- implements -> static-frames
- extends -> layout-layer
