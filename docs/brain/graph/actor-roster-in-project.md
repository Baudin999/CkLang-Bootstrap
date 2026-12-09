---
kind: information
subjects: [stdlib, actors]
named-by: claude
born: 2026-12-09
session: 10a82cde-83ca-4929-9e9d-d5a325e0158e
---
# A project's actor roster lives in the project, never in the stdlib

The actors a project's config lists are compiled into the project's own code, not added to the stdlib's `mod Actors`.
The providers that depend on the config sit on the project's side too. The stdlib is the same for every project.

## Why
A stdlib that changes per project has to be compiled again per project, which made every compiler test rebuild it.
The user chose to move the roster to the project so the stdlib can be compiled once and reused by every test.

## Edges
- serves -> stdlib-checked-once
- relates-to -> actor-config-in-env
- relates-to -> actor-config-generated-union
