---
kind: information
subjects: []
named-by: user
born: 2026-10-28
session: 6c088734-6d0b-4477-bf93-f49e7feb37a3
---
# One ErrorSink collects every error through the entire pipeline and sends it back to the CLI or the IDE

Every layer, from the lexer to LIR, reports its errors into the one ErrorSink; none prints, throws to the user or keeps its own list. Each node in every layer carries an opaque source id, a type in `foundation`, so LIR depends on no AST type. The ErrorSink resolves the id to the source node, its span and the actual source code. An inlined body keeps its own ids plus the id of the call it was inlined into, so an error can say where and through which call. The CLI and the IDE read the same sink.

## Why
In the user's words: "Errors are important and we need to collect them correctly and send that information back to the CLI or the IDE. If we do not have an ErrorSink as a single point of error collection, we are doing something wrong." The node id was the user's proposal: "this way we can get actual source code in the ErrorSink."

## Edges
- refines -> cktest-exact-refusals
