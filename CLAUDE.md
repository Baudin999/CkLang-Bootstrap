# CkLang-Bootstrap

The bootstrap compiler `ckc` for CkLang, rewritten in C# on this branch. master
holds the old Rust compiler and still cuts pins for `~/Projects/CkLang`, whose
`CLAUDE.md` carries the Laws; they decide what CkLang is, and they govern here.

- Spec: tests/cktest (compiler tests), tests/corpus (canonical programs), tests/examples (little apps) and the stdlib
  tests/stdlib (what the compiler delivers, and where the new, correct stdlib grows). The compiler answers to them.
  tests/stdlib_parked is a leftover from the old compiler, not a spec. Nothing answers to it.
- Code: `src/CkLang.Compiler`, `src/CkLang.CLI`. The code is the only record of where the compiler stands.
- Gate: `scripts/test.sh`. Every gate is an error.
- Builds run only through the gate or `scripts/dotnet-guard.sh`, on the E-cores.
  See `cpu_broken.md`.

## The goal

A great compiler for CkLang, one that makes expert language designers and compiler engineers really proud.

- The compiler as a whole is the goal, never the task alone.
- Every change makes the compiler better.
- A shortcut is thrown out, however green its tests.
- New code follows this file, never the existing pattern. A change that touches code that breaks this file moves it
  toward this file.

## The layers

source -> AST -> HIR -> MIR -> LIR -> Emitter. Each layer has one job and names only the layers before it.

- AST: what was written, nothing more. The lexer and the parser.
  Code: `lexer/`, `parser/`.
- HIR: what it means. Desugared to the core forms, names resolved, types checked.
  Code: `hir/`, `resolve/`, `checker/`.
- MIR: what it does. Control flow over typed values. Every optimisation is a MIR pass of its own. No frame offsets,
  no address modes.
  Code: `mir/`, `tomir/`, `proofs/`.
- LIR: how the machine does it. Virtual registers, instruction selection, register allocation, frame layout, calling
  convention. Target limits belong here, never to the language.
  Code: `ir/`, `tolir/`.
- Emitter: it prints. It decides nothing.
  Code: `emitters/`.

Three folders sit outside the chain. `foundation/` is the vocabulary every layer shares. `layout/`, after `ir`, is the
one owner of sizes, alignments, offsets and strides: it lays out every type, and every function's frame over the LIR's
slots once `tolir` has allocated their registers. `driver/` runs the pipeline and comes last.

The folders are under `src/CkLang.Compiler`. `scripts/check-layers.sh` enforces the order.

One ErrorSink collects every error through the entire pipeline, for the CLI and the IDE. Every layer reports into it,
and none throws to the user. Every node carries an opaque source id, and the sink resolves it to the source code.

## How we work

- The open agent picks a task and sends a builder, `BUILDER.md`. A validator, `VALIDATOR.md`, reviews the work and
  sends findings back until it is satisfied. Then it lands the work on `more-ir`. Landing is the one sign of success.
- `todo.md`, when there is one, is a suggestion: a path, not the end state. The next task is the one that makes the
  compiler most beautiful now, not the next line of the todo.
- Every feature runs from source to emitter: one vertical, verified by cktests. No parser without an emitter, no layer
  skipped.
- A cktest verifies; it does not pin sameness. It writes down the expected memory from the language rules, and an
  inspector checks the real running program's real memory against it.
- Derive what the Laws and the design decide. Ask only what they leave open, as one question, because you do not know.
  Never ask to get around the design. A question that comes from habit and not from this language shows you do not
  know what we are building.
- A design question stops the work and goes to the owner.
- No agent loosens a gate to pass.
