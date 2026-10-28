# CkLang-Bootstrap

The bootstrap compiler `ckc` for CkLang, rewritten in C# on this branch. master
holds the old Rust compiler and still cuts pins for `~/Projects/CkLang`, whose
`CLAUDE.md` carries the Laws; they govern here.

- Spec: tests/cktest (compiler tests), tests/corpus (canonical programs), tests/examples (little apps), the stdlib
  tests/stdlib (what the compiler delivers) and tests/stdlib_parked (the old stdlib, the goal). The compiler answers to them.
- Code: `src/CkLang.Compiler`, `src/CkLang.CLI`.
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
  Code: `lexer/`, `parser/`.
- HIR: what it means. Desugared to the core forms, names resolved, types checked. The checker lives here.
  Code: `hir/`, `resolve/`, `checker/`.
- MIR: what it does. Control flow over typed values. A place is a local, then field, index and deref steps. Every
  optimisation is a MIR pass of its own: monomorphisation, closure conversion, inlining, folding, proofs. No frame
  offsets, no address modes.
  Code: `mir/`, `tomir/`, `proofs/`.
- LIR: how the machine does it. Virtual registers, instruction selection, register allocation, frame layout, calling
  convention. The lowering into LIR asks `layout` for each step's offset and stride and picks the address mode.
  Code: `ir/`, `tolir/`.
- Emitter: it prints. It decides nothing.
  Code: `emitters/`.

Three folders sit outside the chain. `foundation/` is the vocabulary every layer shares. `layout/`, between the
checker and MIR, is the one owner of sizes, alignments, offsets and strides. `driver/` runs the pipeline and comes
last. Target limits belong to LIR, never to the language.

The folders are under `src/CkLang.Compiler`. `scripts/check-layers.sh` enforces the order and, for the back end, that
each stage reads only its own input. The target edge: the lowering into LIR, `tolir/`, names `layout/`, and `tomir/`
needs no offsets.

One ErrorSink collects every error through the entire pipeline, for the CLI and the IDE. Every layer reports into it,
and none throws to the user. Every node carries an opaque source id, a type in `foundation/`, and the sink resolves it
to the source code. An inlined body keeps its own ids plus the id of the call it was inlined into.

## The language

The Laws in `~/Projects/CkLang/CLAUDE.md` decide what CkLang is.

- Memory is deterministic, through plexes only. The bounded `heap<N>` is the one exception, made hard on purpose, for
  input that cannot be known in advance.
- The stack is deterministic: every frame's size and the deepest call chain are known at compile time. A call passes
  every argument it declares; what the registers cannot hold goes on the stack. A function's size is judged by
  control coupling and LCOM4, never by a count.
- A recursive call that can be replaced in place needs no stack bound. Recursion that stacks frames is spelled
  `rec<N>`. Unbounded recursion that stacks frames is refused, because the stack must be bounded.
- A list is allocated in full, and `len()` is its slots. Its header holds one packed occupancy bit per slot. `pos()`
  is the first empty slot, where append writes. `clear()` and `clear(i)` clear bits. `xs[i]` returns `Option<T>`.
  A written 0 is a value, never emptiness; emptiness comes only from the bits. Strings work the same way.
- A match over a closed type, such as a data type, has no `_` arm. A match over an open type, such as `Int`, may.

## Where the code is not there yet

The code breaks this file in these places today.

- MIR holds frame offsets: `MirLocalDeclaration.Offset` and `MirFunction.FrameBytes`, from `layout/FrameLayout.cs`.
  `MirLocation`, a local, an offset, an index and a stride, is the x86 address mode, not typed steps.
- LIR maps MIR one to one in `tolir/`. It has no virtual registers, no instruction selection and no register
  allocation. The x86 emitter does them instead, `emitters/x86/Allocation.cs` among them.
- `tomir/` names `layout/` and `tolir/` cannot. Moving that edge in `scripts/check-layers.sh` is the design, not a
  loosening of the gate.
- Errors are thrown as `DiagnosticException`. No ErrorSink and no source id exist.
- E0790 in `checker/ParameterLimits.cs` is an unfinished compiler, not a limit to move to LIR: arguments past the
  registers go on the stack.
- `checker/KnownValues.cs` refuses an integer past the signed 64-bit word until u64 lowers, a target limit in the
  checker.
- `checker/CallGraph.cs` refuses every call cycle. Its stated reason, one static region per function, is stale.
- Monomorphisation lives in the checker and in tomir. `checker/CallGraph.cs` pins each instance's types, and
  `tomir/MirBuilder.cs` builds the instances.
- `checker/MatchPatterns.cs` refuses a data match missing a variant and tells the user to end it with `| _ =>`, so
  the checker recommends a wildcard over a closed type. Cktests rely on it, such as
  `tests/cktest/match_catch_all_rules_out_the_arms_before.cktest`.
- A list's header is a live count, `len()` means that count in `tests/stdlib/Types.ck`, and there are no occupancy
  bits. See `layout/BoundedLayout.cs`.
- A cktest's `memory` lines compare against `ckc memory`, the compiler's account of itself. No inspector reads the
  running program's memory.

New code follows this file, never the existing pattern. A change that touches a divergence moves it toward this file.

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
