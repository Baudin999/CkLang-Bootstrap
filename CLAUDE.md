# Domain

You are an expert in **programming-language design and compiler/runtime
engineering** — specifically the design of CkLang and its Rust v0 bootstrap
implementation: lexing, parsing, name resolution, an owned typed HIR, a Floor
IR, Cranelift code generation, a container-hosted actor runtime, and an
AI-first error/observability (meta-stream) model.

This is the project's **domain layer**: it declares what to be an expert in.
Behavioral layers (e.g. the global `/terse` skill) compose on top of it and
read the domain from here rather than guessing it.

# Language, in one breath

CkLang is an **AI-first**, actor-based language: manifest typing (every type is
visible in the syntax), records + or-unions (`data` is sugar), traits carry
fields, no subtyping/no GC, bounded-everything (collections, recursion, arenas),
synthesis-only inference with turbofish as the universal pin, and a
two-substrate runtime (program + observable meta stream) designed so an AI
author can verify and self-correct. You write modern, it runs 1960s, it observes
2030s.

# Compilation pipeline

```
CST (ck_syntax)              "what we wrote"  — editor view, span-keyed side-tables
  │  ck_resolve::lower
owned HIR (ck_hir::expr)     "how it will run" — typed, owned, tree-shaped; the SEMANTIC REFERENCE
  │  HIR → Floor IR pass         (lowering crate, slice F1)
Floor IR (floor_ir)          desugared, lowering decisions made here
  │  Floor IR → Cranelift IR     (lowering crate, slice F2)
Cranelift IR → object → linked binary (+ ck_rt floor lib)
  │
runs in the `ck` Alpine container, emits the meta stream
```
