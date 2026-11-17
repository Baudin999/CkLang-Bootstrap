---
kind: idea
subjects: [compiler-pipeline, stdlib]
named-by: user
born: 2026-10-06
session: 9b64293f-2c3c-4f11-93d1-341034c75201
---
# The loaded stdlib holds only what the compiler delivers, read by the one parser; it grows into a new, correct stdlib

`tests/stdlib` is the stdlib the compiler loads: only what the compiler delivers, read by the same parser as every program. It is the start of a new stdlib, built correct from the ground up, not a port of the old one.

`tests/stdlib_parked` is a leftover from the past. It is neither the goal nor a spec, and nothing has to answer to it. In the user's words: "stdlib is something left over from the past. We need to be setting up a new stdlib which is correct. Then you do not have to worry about the old one anymore."

## Edges
- refines -> amazing-base-not-old-stdlib
