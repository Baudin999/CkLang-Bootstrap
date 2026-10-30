---
kind: information
subjects: []
named-by: user
born: 2026-10-30
session: 0214864d-1586-4d04-94ce-dd232ba14bb0
---
# A cktest tests a program the real language can produce, never a scenario that cannot happen

A cktest is a program a user could write against the real stdlib, or an alternative scenario the language allows. It never builds a world that cannot exist, such as a stdlib declaring an operation the compiler has no code for, only to reach an error path. An error path that no real program can reach is not tested; it is a compiler defect if it is ever reached, and it goes. Alternative scenarios are welcome in testing, as long as each is one the language can really meet.

## Why
In the user's words: "it should not happen to have a test specifically for a scenario which cannot happen. We do not test illusions or hallucinations, we test a real language."

## Edges
