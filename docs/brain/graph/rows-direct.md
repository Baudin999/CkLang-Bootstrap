---
kind: information
subjects: [effects-and-config]
named-by: user
born: 2026-10-06
session: 9b64293f-2c3c-4f11-93d1-341034c75201
---
# Effect rows are direct: name an effect where it is used

A function's `effect` row names the effects whose operations it performs itself. A caller does not repeat them:
`fn log(n: Int) effect Log -> Unit` performs `Log`, and `fn report(n: Int) -> Unit { n |> log; }` names no effect.
A row that names an effect the function never performs is idle and refused.

## Why
Transitive rows would stack through every part of the application. In the user's words: "Effects are only where they
are used. We trap errors from the effects, up the chain we do not need to know that an effect is used."

## Edges
- relates-to -> trap-before-code
- relates-to -> effect-before-arrow
