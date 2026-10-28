# CkLang-Bootstrap

The bootstrap compiler `ckc` for CkLang, rewritten in C# on this branch. master
holds the old Rust compiler and still cuts pins for `~/Projects/CkLang`, whose
`CLAUDE.md` carries the Laws; they govern here.

- Spec: tests/cktest (compiler tests), tests/corpus (canonical programs), tests/examples (little apps), the stdlib
  tests/stdlib (what the compiler delivers) and tests/stdlib_parked (the old stdlib, the goal). The compiler answers to them.
- Code: `src/CkLang.Compiler`, `src/CkLang.CLI`. Contract: `src/architecture.toml`.
- Gate: `scripts/test.sh`. Every gate is an error.
- Builds run only through the gate or `scripts/dotnet-guard.sh`, on the E-cores.
  See `cpu_broken.md`.

## The goal

A great compiler for CkLang, one that makes expert language designers and compiler engineers really proud.

- The compiler as a whole is the goal, never the task alone.
- Every change makes the compiler better.
- A shortcut is thrown out, however green its tests.

## The layers

source -> AST -> HIR -> MIR -> LIR -> Emitter. Each layer has one job and names only the layers before it.

- AST: what was written, nothing more. The lexer and the parser.
- HIR: what it means. Desugared to the core forms, names resolved, types checked. The checker lives here.
- MIR: what it does. Control flow over typed values, with the memory shape `layout` gives it. Every optimisation is a
  MIR pass of its own: monomorphisation, closure conversion, inlining, folding, proofs. No frame offsets, no address
  modes.
- LIR: how the machine does it. Virtual registers, instruction selection, register allocation, frame layout, calling
  convention.
- Emitter: it prints. It decides nothing.

`layout` is the one owner of sizes, alignments, offsets and strides. Target limits belong to LIR, never to the language.

## How we work

- The open agent picks a task and sends a builder, `BUILDER.md`. A validator, `VALIDATOR.md`, reviews the work and
  sends findings back until it is satisfied. Then it lands the work on `more-ir`. Landing is the one sign of success.
- `todo.md` is a suggestion: a path, not the end state. The next task is the one that makes the compiler most
  beautiful now, not the next line of the todo.
- Every feature runs from source to emitter: one vertical, pinned by cktests. No parser without an emitter, no layer
  skipped.
- When in doubt, ask, because you do not know. Never ask to get around the design. Memory is deterministic. Lists are
  allocated in full, `len()` is the length, `pos()` is where we are, and append never creates a new list. A question
  that comes from habit and not from this language shows you do not know what we are building.
- A design question stops the work and goes to the owner.
- No agent loosens a gate or `architecture.toml` to pass.
