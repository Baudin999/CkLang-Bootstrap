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
  convention. The lowering into LIR asks `layout` for each step's offset and stride and picks the address mode. The
  target is x86-64-v3, Haswell and later, so instruction selection may pick `tzcnt` and the other instructions of that
  level.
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
- A recursive call replaced in place adds no frame. Every recursive function, in place or stacking frames, is spelled
  `rec<N>`: N bounds its levels, rounds and frames alike. Unbounded recursion is refused, because the stack must be
  bounded.
- A list is allocated in full, and `len()` is its slots. Its header holds one packed occupancy bit per slot. `pos()`
  is the first empty slot, where append writes. `clear()` and `clear(i)` clear bits. `xs[i]` returns `Option<T>`.
  A written 0 is a value, never emptiness; emptiness comes only from the bits. Strings work the same way.
- A match over a closed type, such as a data type, has no `_` arm. A match over an open type, such as `Int`, may.
- An `if` whose condition is known, or a `match` whose subject is known, has exactly one branch or arm that is code;
  every other is dead. Known means the checker's known values, `checker/KnownValues.cs`, and a type test on a type
  parameter is known in each instance. A dead branch is type-checked, and nothing else: it lowers to nothing, its
  locals take no slot, its calls are no call sites, and a raise known in it is not refused, since it never runs.

## Where the code is not there yet

The code breaks this file in these places today.

- LIR maps MIR one to one in `tolir/`. It has no virtual registers, and for words no instruction selection: the x86
  emitter selects the instructions and the scratch registers they go through. For f32 and f64,
  `tolir/FloatSelection.cs` selects the SSE instructions and names the float registers they go through, and the
  emitter prints them.
  `tolir/RegisterAllocation.cs` gives a slot one register for its whole function, with no live ranges.
- `checker/CallGraph.cs` refuses, as not delivered yet, a call cycle that runs one of its functions at other types.
- The Laws want the stack exact, and `tolir/StackAccount.cs` still counts more than a run can take in these shapes.
  Inside a call cycle each head takes its full N, and every function of the cycle stacks with it, though two paths
  around one head never stack together. Across instances, one count runs only along calls from a function that bounds
  itself to another of its recursion: a count reached through a call from a lambda takes its full N again, and so does
  each head of a recursion with several heads in one cycle. An instance chain nested inside another recursion's cycle
  gives each instance that stacks frames of itself its own N.
- Monomorphisation lives in the checker and in tomir. `checker/CallGraph.cs` pins each instance's types, and
  `tomir/MirBuilder.cs` builds the instances.
- `clear(i)` keeps its spelling, and the checker knows its index, `checker/TypeChecker.cs`, because the stdlib cannot
  yet declare one name with two parameter lists: `Collection` in `tests/stdlib/Types.ck` declares `clear(c)` alone.
- An overflow, a divisor of 0 or a shift's amount outside its width not proven absent is a warning,
  `proofs/Warnings.cs`, and the program crashes at run time when it happens, where the Laws want a compile error once
  trapping arithmetic errors is built. The claim of the MIR check, `mir/MirFits.cs`, is the one place the error will
  take it over.
- A fractional literal is the one place the compiler knows the stdlib's `Decimal` by name, and that a
  `Decimal<places>` counts units of 10^-places: `checker/DecimalLiterals.cs`. Literal claims, by which a type claims
  its own literal syntax in CkLang, will take it over.
- `T::checked(e)` is the second place the compiler knows a stdlib name: `checker/ArithmeticCalls.cs` knows the stdlib's
  `IntegerBound` by name, and which of its variants answers each arithmetic error. This is a divergence.
- A cktest's `memory` lines compare against `ckc memory`, the compiler's account of itself. The inspector reads the
  running program's frames only at a function's entry and its return, the first time it reaches each, and only the
  locals that live in memory, a `frame` line: no value in a register is read, and no pause stops at a statement. A
  `binary` line reads only the stack bytes the built binary asks the crt to map.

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
