---
kind: information
subjects: []
named-by: user
born: 2026-10-28
session: 6c088734-6d0b-4477-bf93-f49e7feb37a3
---
# One ErrorSink collects every error through the entire pipeline and sends it back to the CLI or the IDE

Every layer, from the lexer to LIR and the emitter, reports its errors into the one ErrorSink; none prints, throws to the user or keeps its own list. Each node in every layer, AST, HIR, MIR and LIR alike, carries an opaque source id, a type in `foundation`, so LIR depends on no AST type and a back-end error still points at the source. The ErrorSink resolves the id to the source node, its span and the actual source code. An inlined body keeps its own ids plus the id of the call it was inlined into, so an error can say where and through which call. The CLI and the IDE read the same sink.

A compiler defect, a state the compiler should never reach, is an exception that the driver traps and pushes into the same sink, with a kind of its own, `compiler`, apart from the user's errors. Nothing reaches the user as a raw exception. A `compiler` diagnostic always fails the build and the test run, and its verbose rendering carries the stack trace, so a bug never passes for an ordinary message.

The kind says only whose fault an error is, the user's program or the compiler; what the error is stays with its error code. Warnings may come later as a kind of their own.

The sink carries every distinct error at a span: several errors on the same token or span all reach the user, and no error removes another because it sits at the same place. The sink drops only an exact duplicate, the same message at the same place.

The shape follows the user's own hand-written sink in `~/Projects/zdragon-swarm/Compiler/ErrorSink.cs`: one sink object, every phase adds to it, each error carries a kind, and the compilation result exposes the sink's errors.

## Why
In the user's words: "Errors are important and we need to collect them correctly and send that information back to the CLI or the IDE. If we do not have an ErrorSink as a single point of error collection, we are doing something wrong." The node id was the user's proposal: "this way we can get actual source code in the ErrorSink." Leaving MIR and LIR nodes without source ids "feels like a source of problems", because a back-end error would have no source to point at. Compiler defects, in the user's words, "are an exception which we trap and push to the ErrorSink with a special kind". On errors at one place: "ErrorSink should be able to carry multiple errors for the same token or span", since a sink that drops an error for sitting where another sits loses precision.

## Edges
- refines -> cktest-exact-refusals
