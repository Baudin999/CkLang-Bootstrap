---
kind: decision
phase: concrete
subjects: [effects-and-config]
named-by: user
born: 2026-10-06
session: 9b64293f-2c3c-4f11-93d1-341034c75201
---
# Effect rows are direct: name an effect where it is used

## Why
Transitive rows would stack through every part of the application.

## Edges
- supersedes -> rows-transitive
- built -> commit:dc06ccf8
