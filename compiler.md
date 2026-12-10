# How ckc turns source into a running program

This document describes the compiler as master holds it at commit 5ada6c93. It describes the code, then holds the code
against the layer rules in `CLAUDE.md`. The last section lists where they differ.

`ckc` is a C# program. It reads a project directory of `.ck` files, checks it, lowers it through four representations
and writes a static x86-64 Linux binary. No libc and no C compiler take part. GNU `as` assembles the one assembly file
and `ld` links it with a small hand-written runtime, the crt.

Contents:

1. The whole pipeline
2. The steps, one section each
3. The ErrorSink and source ids
4. A worked example
5. Glossary
6. Where the code differs from the layer rules

## 1. The whole pipeline

The user named six steps: source, AST, HIR, MIR, LIR and the emitter. The compiler runs more. The steps those six names
hide are marked "forgotten" in the diagram and in the table after it.

```mermaid
flowchart TD
    subgraph load["Driver: load"]
        A0["project directory<br/>.ck, .ckh, config.dev.ck"]
        A1["stdlib read and parse<br/>(once per run, Operators.ck first)"]
    end
    A0 --> L1
    A1 -->|"LexerRules, OperatorTable"| L1

    subgraph front["Front end"]
        L1["Lexer<br/>CoreLexer"] -->|"Token stream"| P1["Parser<br/>SourceParser"]
        P1 -->|"SourceFile (AST)"| H1["HIR builder<br/>HirBuilder: desugar"]
        H1 -->|"HirProgram, names unresolved"| R1["Name resolver<br/>NameResolver (forgotten)"]
        R1 -->|"HirProgram, Symbol slots sealed"| C1["Checker<br/>Checking steps, TypeChecker"]
    end

    C1 -->|"CheckedProgram: types, call graph,<br/>instances, known values"| M1

    subgraph mid["Middle end"]
        M1["MIR builder<br/>MirBuilder, one MirFunction per instance"]
        M1 -->|"MirProgram"| M2["Closure conversion<br/>ClosureConversion"]
        M2 -->|"MirProgram, no function values"| M3["Proofs<br/>Proving: prove, warn, refuse,<br/>remove checks"]
        M3 -->|"Proven.Program: MirProgram"| MD["Deciding<br/>Deciding (forgotten)"]
        MD -->|"MirProgram, decided branches cut"| M4["Inlining<br/>Inlining (forgotten)"]
        M4 -->|"MirProgram, calls inlined"| M5["Folding<br/>Folding (forgotten)"]
    end

    LY["Layout<br/>Layouts, LayoutRules (forgotten)"]
    M5 -->|"MirProgram, constants folded"| T1

    subgraph back["Back end"]
        T1["Lowering to LIR, per function<br/>FunctionLowering, StatementLowering,<br/>TerminatorLowering"]
        LY -.->|"sizes, offsets, strides"| T1
        T1 --> T2["Register allocation<br/>RegisterAllocation (forgotten)"]
        T2 --> T3["Frame layout<br/>Layouts.Frame (forgotten)"]
        LY -.->|"the frame over IrSlots"| T3
        T3 --> T4["Jump threading<br/>JumpThreading (forgotten)"]
        T4 --> T5["Instruction selection<br/>MachineSelection"]
        T5 -->|"IrProgram: every root"| T6["Stack account, static data, root entries<br/>StackAccount, StaticLowering, RootEntry"]
        T6 -->|"IrProgram"| B1["One binary: Binaries.From<br/>the functions one root reaches (forgotten)"]
        B1 -->|"IrProgram, one root"| E1["Emitter<br/>X86Emitter: prints"]
    end

    E1 -->|"assembly text"| AS["as (forgotten)"]
    AS --> LD["ld, with the crt (forgotten)"]
    LD --> OUT["linked ELF binary"]

    SINK(["ErrorSink<br/>every step reports into it"])
    L1 -.-> SINK
    P1 -.-> SINK
    H1 -.-> SINK
    R1 -.-> SINK
    C1 -.-> SINK
    M1 -.-> SINK
    M3 -.-> SINK
    T1 -.-> SINK
    E1 -.-> SINK
    AS -.-> SINK
    LD -.-> SINK
```

The driver runs the steps in this order and stops at the first phase that leaves an error in the sink, with two
exceptions. The resolver's refusals do not stop the load: `Project.Load` keeps a project whose names were refused, so
the check goes on, and stops only for a refused stdlib (see 2.5). The checker abandons a refused tree and goes on with
the next step (see 2.6). `Compilation` in `driver/` holds the back half. `Project.Load` and `CheckedProject.Load` hold
the front half.

| Step | Real code | Output | Named by the user |
| --- | --- | --- | --- |
| Stdlib read and parse | `driver/Stdlib.cs` | `Stdlib` | forgotten |
| Lexer | `lexer/` | `Token` stream | forgotten |
| Parser | `parser/` | AST, `SourceFile` | yes, AST |
| HIR builder | `hir/HirBuilder.cs` | `HirProgram` | yes, HIR |
| Name resolver | `resolve/` | symbols in HIR slots | forgotten |
| Checker | `checker/` | `CheckedProgram` | yes, part of HIR |
| MIR builder, with monomorphization | `tomir/` | `MirProgram` | yes, MIR |
| Closure conversion | `mir/ClosureConversion.cs` | `MirProgram` | forgotten |
| Proofs | `proofs/` | `Proven` | forgotten |
| Deciding | `mir/Deciding.cs` | `MirProgram` | forgotten |
| Inlining | `mir/Inlining.cs` | `MirProgram` | forgotten |
| Folding | `mir/Folding.cs` | `MirProgram` | forgotten |
| Lowering to LIR | `tolir/`, `ir/` | `IrProgram` | yes, LIR |
| Layout, asked by the lowering | `layout/` | `TypeLayout`, and the `IrFrame` of a function | forgotten |
| Register allocation, frame layout, jump threading, selection | `tolir/` | `IrFunction` | forgotten |
| Stack account | `tolir/StackAccount.cs` | `IrStack` | forgotten |
| Binary selection | `tolir/Binaries.cs` | `IrProgram`, one root | forgotten |
| Emitter | `emitters/x86/` | assembly text | yes |
| Assemble and link | `driver/Toolchain.cs`, `crt/` | ELF binary | forgotten |

The layer order is enforced by `scripts/check-layers.sh`:

`foundation <- lexer <- parser <- hir <- resolve <- checker <- mir <- tomir <- proofs <- ir <- layout <- tolir
<- emitters <- driver`

A layer may name earlier layers, never later ones. The script narrows some layers further: `mir` and `ir` name only
`foundation`, `proofs` names `foundation` and `mir`, `layout` and `emitters` name `foundation` and `ir`.

## 2. The steps, one section each

Every section follows one shape: responsibility, takes in and hands on, decides, never does, folder. A small step that
is a part of a larger one keeps the shape and leaves out the folder, which its parent names.

### 2.1 Stdlib read and parse

- Responsibility: read the stdlib once and give every compile the parse of its units.
- Takes in: the stdlib directory (`tests/stdlib` today), as a `SourceTree`. Hands on: a `Stdlib` holding `Units`
  (`IReadOnlyList<SourceFile>`), `Rules` (`LexerRules`), `OperatorTable` and `TypesUnit`.
- Decides: which glyphs are operators, and which files are units: every `.ck` and `.ckh` file of the folder, in the
  ordinal order of the names. Only two units are looked up, each by the module it declares: `mod Operators`, parsed
  first with the structural glyphs alone, and `mod Types`, which `TypesUnit` holds. The operators the first declares
  decide how every other unit and every program lexes and parses. Deleting an operator declaration makes its symbol a
  lex error. A unit is shown as `stdlib/<file>` in a refusal, whatever directory it was read from.
- Never does: build HIR. One `Stdlib` serves many compiles, so it holds the parse alone and each compile builds its own
  HIR of these units.
- Units: `Floor.ckh` (machine leaves), `Types.ck` (aliases, String, List), `Prelude.ck` (operator traits and impls),
  `Operators.ck`, `Assertions.ck` and `Crash.ck` (the `Assert` effect and its provider), `Terminal.ckh`,
  `Terminal.ck` and `StdioConsole.ck` (the `Console` effect and the errors its reads answer, their hints, its provider
  and its mock).
- Folder: `driver/Stdlib.cs`.

### 2.2 Lexer

- Responsibility: turn one `SourceText` into tokens that keep every byte.
- Takes in: `SourceText`, `LexerRules`, `ErrorSink`. Hands on: `Token` values. Whitespace and comments ride as leading
  trivia, so concatenating the tokens rebuilds the file byte for byte.
- Decides: where each token ends, with the longest glyph first, so `->` wins over `-`. It decodes string and char
  escapes and number literals.
- Never does: read grammar. It reports the first character it cannot lex into the sink and stops there.
- Folder: `lexer/`.

### 2.3 Parser (AST)

- Responsibility: say what was written, nothing more.
- Takes in: tokens, `OperatorTable`. Hands on: a `SourceFile` (the AST) for a `.ck` or `.ckh` file, or a `ConfigFile`
  for `config.<env>.ck`: the word `config` and the fields of its one value, each read as a record literal's field is.
- Decides: the tree shape. Expressions use precedence climbing over the operator table. `a::b` is always a path. A `-`
  before an integer is the literal's sign.
- Never does: decide which items a program may declare, resolve a name or check a type. Those are the checker's.
- Holds the round trip: every node lists its tokens and children in order, so the tree prints back as the exact file.
  `ckc roundtrip` checks it. It stops at the first error.
- Folder: `parser/`, nodes in `parser/ast/`.

### 2.4 HIR builder

- Responsibility: desugar the AST into one small language the checker reads.
- Takes in: the stdlib's `Units`, the project's headers and sources, the operator table, the config file and the sink.
  Hands on: a `HirProgram`.
- Decides: how each sugar becomes a core form. Parentheses go. `for`, `while` and comprehensions become one `HirLoop`
  and `HirCollect`. `target = value` becomes the write `mut target with value` is. `a && b` and `a || b` become the
  `if` that `Operators.ck` writes for them. A function body written as `= value` becomes a block. A pipe
  `a |> f |> (n: Int) => e` becomes a `HirPipe` of steps: a step by its name a `HirNamedStep`, the call `f(_)` on a
  `HirPiped`, the value coming down, and a lambda step a `HirLambdaStep`, its parameters and body, which is no lambda
  value but code of the function it is written in. A node the source never wrote, such as a desugared loop, gets a synthetic span inside
  what it came from.
- The config file is one value of the record `Config`, which `ConfigDesugaring` declares for the project:

  ```
  config {
    effects: [ Meter { provider: Gauge } ],
    actors: [ Pong, Ping ]
  }
  ```

  `effects` lists `EffectConfig`, a data type with a variant for each effect a module provides. The variant's `provider`
  is of a data type with a variant for each module that provides the effect, as `MeterProvider`. Who provides which
  effect is read once, from each `mod … provides` line as written, into the `Providers` the `HirProgram` carries, which
  the checker resolves each operation by. `actors` lists
  `ActorConfig`, a data type with a variant for each actor of the project. Each list holds each variant once at most,
  which is its capacity, and a list of no variant is no field: a project of no actor has no `actors`. An entry holds
  only the fields the compiler gives a meaning, none yet, so `instances` is refused. The value is data: records, lists,
  variants by their names or paths and literals. The language checks it as every value: a field the record or a variant
  does not declare is refused, and so is a field it leaves out. The config file becomes the module `config`, which no
  other file reaches: those types and the value, a `HirConfig`, which holds what the value says, the provider each
  effect it lists chooses and the actors it lists, in the order the Supervisor starts them and serves them each round. It
  comes first among the project's files, so a project type that takes the name of one of its types is refused as a
  shadow. An effect or an actor listed twice, and an actor not listed, are refused at the build of the HIR.
- Actors: `ActorDesugaring` turns an `actor` into the record of its state and impls of the traits of the stdlib's
  `Actors.ck` and `Mailboxes.ck`. The mailbox is the seam between the Supervisor and an actor: every message goes
  through the effect `Supervisor`, whose provider calls the actor's `Inbox`, and the mailbox answers the ticket of the
  call or that it is full. A program writes `Supervisor::send<A>(m)`. `await Supervisor::send<A>(m)` becomes a
  `HirAwait`: `let await.askedK: Option<MailTicket>` binds what the send answers once the checker sends it as `ask`,
  `await.ticketK: MailTicket` binds the ticket its `Some` holds, and `Supervisor::takeAnswer(await.ticketK)` takes the
  answer. The MIR ends the call flushed at once on `None`, a message the Supervisor did not deliver, and stops it at its
  await point on `Some`.
- Never does: resolve a name. Every name stays as written.
- Every HIR node carries a `HirSpan` and slots, one `Slot<T>` per fact a later pass settles. A slot names the pass that
  may write it, is written once, and is readable only after its phase is sealed. A pass cannot skip a node, because an
  unwritten slot fails the seal.
- Folder: `hir/`, nodes in `hir/nodes/`.

### 2.5 Name resolver (a forgotten step)

- Responsibility: settle what every name refers to, before any type is known.
- Takes in: the `HirProgram` and its `Types` file. Hands on: the same `HirProgram` with each name's `Symbol` written
  into its slot, then sealed.
- Decides: the declaring node where the scope settles it, an open symbol where only types can (a method name, a
  variant), and a refusal where a name names nothing or a table holds it twice. A refusal is a symbol too, holding its
  diagnostic. It decides each module's full name: a file's folders are its namespace, so `Game/Net/Bla.ck` with
  `mod Bla` is `Game::Net::Bla`, and a module named like its folder is that folder's own, `Game::Net::Socket` of
  `Game/Net/Socket/Socket.ck`. A path reaches a module through its namespace, or from a file in a folder by a
  neighbour's short name. `ModuleTable` owns the namespaces.
- Never does: guess. An open symbol lists what it may be and the checker closes it. It reports every refusal and goes
  on. If it refuses the stdlib, no program is read over it.
- Folder: `resolve/`. Symbols are in `hir/symbols/`.

### 2.6 Checker

- Responsibility: decide what the program means and whether it is allowed.
- Takes in: the resolved HIR, the stdlib types file, the config name and the roots. Hands on: a `CheckedProgram` and the
  roots (`CheckedProject`). The types and facts are in the HIR slots. `CheckedProgram` holds `Records` (`RecordSet`),
  `Roster` (`TraitRoster`), `Calls` (`CallGraph`), `Known` (`KnownValues`) and `Items` (`LanguageItems`: the stdlib's `Int`,
  `Bool`, `Char` and `Unit`, found once, named only by `LanguageNames`).
- Decides: types, traits and operators, effects, recursion bounds, narrowing, dead branches and which function instances
  exist.
- The entry point: `EntryPoint` finds `fn main` of the module `Main` at the project's root and holds its result to an
  `Int`. `Project.Load` asks it whether the program has one once its names are resolved, `CheckedProject` asks it for
  the first root, and `Checking` asks it to check the result.
- Never does: place anything in bytes or name a machine. A `CkType` carries no size or offset.
- How it runs: `Checking.Steps()` yields an ordered sequence of `Step` records. The driver runs each step, marked in the
  sink as working on the tree it reads. A step that refuses reports and stops with a `ReportedRefusal`. The pass
  abandons that tree and goes on with the next step, so one run reports every refusal. A fatal step ends the pass.
- The steps, in order:
  1. each item the program may declare, held to `ProgramItems`;
  2. the stdlib's types, then `Int`, `Bool`, `Char` and `Unit` (fatal);
  3. the types of the stdlib, then those of the program: records, data types, aliases, newtypes, impl signatures;
  4. each root;
  5. each provider's answers and its mock's;
  6. each stdlib impl method, each constant, the config file's value, each field of a mock's state;
  7. the body of each mock answer, `checker.Fn(answer)`;
  8. each mock checked to change its state, `checker.RequireChanged(mock)`;
  9. each body, with `TypeChecker.Fn`;
  10. the recursion bound of each header signature, and that signature against its body;
  11. the call graph, `Calls.Reach` (fatal): the instances every call reaches;
  12. each function's recursion bound, the sums of value parameters its instances take, its known values;
  13. that no type holds itself (`FiniteTypes`).
- The pipe (`Pipes`): each step takes the sides of the value coming down that its one parameter names, and every other
  side skips the rest of the chain. A value that is no union goes into the step as the direct call's argument, a
  literal typed by the parameter and an integer widened. The chain's type is the last step's answer and every side that skipped, as one flat
  union, a type from two places one side. A step that takes no side coming down (E0988), names one that does not come
  (E0989), is generic (E0990), takes no parameter or several (E0991), or is a lambda whose parameter writes no type
  (E0992) is refused. A step by its name or a `Fn` parameter is checked as its call, so it lends as the call would:
  the first step's mut parameter lends the chain's first value, or the one side of it the step takes, where it lies,
  and a later step's lends a call's answer, which is refused (E0944); several sides of a union of more lie in it as no
  value of their own, refused (E0995). A pipe stands as a statement where it answers
  Unit, as a call does (E0863).
- Rules it owns: effect rows (`EffectRows`), traits and coherence, the dead-branch rule (`KnownValues`), the table of
  Floor leaves (`FloorLeaves`) and the call graph with its instances (`FunctionInstance`). A branch the dead-branch rule
  leaves dead is no code in the language: its calls are no call sites, and it adds no effect, cycle, instance, stack or
  refused raise. The checker knows values only to decide that and to refuse what raises whenever it runs; folding them
  is the MIR's. What a Floor operation answers over known integers is `FloorOperations.Fold`, in `foundation/`, which
  the checker and the MIR passes share.
- Effects: an effect declares a contract. A provider module (`mod StdioConsole provides Console`) answers every
  operation with a function of the same name and types. `config.dev.ck` chooses the provider when there are several,
  as `effects: [ Meter { provider: Gauge } ]`.
  Each call of an operation is then a static call, so an effect costs nothing at run time. A provider holds its own
  `mock` block. A test's run calls the mock where `main`'s run calls the provider, as the instance flagged `Mocked`.
  The call graph's walk reaches both at each call of an operation, the provider's function and the mock's at the same
  types, so a generic operation's mock, as the `Supervisor` mock of `RoundRobin`, is made at each type a test's run
  calls it at. A stdlib function calls an operation under the same rules. The stdlib is checked once, before any config
  chose a provider, so its call is checked against the effect's declaration and deferred; each program's call graph
  wires it, once a run reaches it, to the provider the config chooses, or to that provider's Floor leaf in place, and
  refuses it with E0503 at the stdlib's call when the effect has no provider.
- Folder: `checker/`. Checked-node types are in `hir/checked/`, types in `hir/types/`.

### 2.7 Layout (a forgotten step)

- Responsibility: be the one owner of sizes, alignments, offsets and strides, of types and of function frames.
- Takes in: a `TypeTable` and the target's reach (`IrTarget.Reach`); for a frame, the layout of each `IrSlot`, the
  named locals, the passed slots and the registers the lowering into LIR allocated. Hands on: `TypeLayout`,
  `FieldLayout`, `RecordLayout`, `DataLayout`, `BoundedLayout`, and the `IrFrame` of a function.
- Decides: every field takes its natural alignment and keeps source order. A record's size rounds up to its most-aligned
  field. A data or union value stores its tag first, in the narrowest unsigned integer that counts its cases, then its
  case. A bounded list stores one occupancy bit per slot first, then its elements inline. A type past the reach has no
  layout, and a value of it is refused where the program holds one.
- Never does: read the HIR or the MIR. It answers for a type of the `TypeTable` and for the slots of the LIR alone.
- Where it sits (`lir-owns-memory-layout`): after `ir`, naming `foundation` and `ir`. A function's frame depends on
  which slots live in registers, so it is known only once the lowering into LIR has allocated them:
  `tolir/FunctionLowering.cs` and `tolir/RootEntry.cs` ask `Layouts.Frame` then, and only `layout/` builds an
  `IrFrame`. The checker and the MIR builder place nothing in bytes. `ckc memory` (`driver/LayoutReport.cs`) reports
  the frames and the stack of the LIR that `Compilation.Lower` hands the binary, after every MIR pass and the proofs.
  It reads only that LIR and its type table: each frame carries every local the source names, in a register or in
  memory.
- Folder: `layout/`.

### 2.8 MIR builder, with monomorphization

- Responsibility: say what the program does, as control flow over typed values.
- Takes in: `CheckedProgram`, the roots, a `TypeTableBuilder`, the sink. Hands on: a `MirProgram`: `Functions`, `Roots`,
  the one `TypeTable`, and `Statics` (`MirStatic`).
- Decides: one `MirFunction` per function instance, built once and named by what it is (`FunctionNames`, for example
  `twice<give>`). Instances are queued as calls reach them, starting at every root, so the MIR holds exactly the
  instances the program reaches. This is where generics are specialised: no type parameter reaches MIR. Each concrete
  type takes an id in the type table. `rec<N>` becomes level counts passed as hidden arguments (`MirRecursion`,
  `RecursionTranslation`). A self-call the checker marked in place becomes a jump back to the start; the one rule of
  what a tail position is lives in `hir/TailPositions.cs`, which the checker marks by and the translation reads. A
  constant or a mock's state field stored in bytes becomes a `MirStatic`. A pipe (`PipeTranslation`) tests the tag of
  the value coming down once for each step that takes only some of its sides: a side that skips is written at once as
  the chain's value, with its tag where the chain is a union, and leaves for the join, so no later step tests it.
- Never does: place anything in bytes. A `MirPlace` is a local and steps (`MirField`, `MirIndex`, `MirTag`,
  `MirVariant`, `MirDeref`), with no offset, stride or address mode. It reads what the checker settled and decides no
  type or effect itself.
- Shape: a function is blocks of straight-line `MirStatement`s (`MirAssign`, `MirPut`, `MirCopy`, `MirCheckFits`,
  `MirCheckBound`, `MirMark`, `MirOccupy`, `MirZero`), ended by a `MirTerminator` (`MirGoto`, `MirBranch`, `MirCall`,
  `MirReturn`, `MirRaise`). `MirAssign` takes an rvalue such as `MirLeaf`, `MirLoad`, `MirUse` or `MirFloat`. A
  `MirLeaf` that can overflow carries its claim in `MirFits`.
- The name "monomorphization": the checker's call graph decides which instances exist. `MirBuilder` builds one function
  for each. No separate pass runs.
- Folder: `tomir/`, node types in `mir/`.

### 2.9 MIR passes

The driver runs six MIR steps, in this order. After each step that rewrites the MIR it holds the result to
`SourceRule`: every node carries a source id its map knows. The proofs check the program as it is written, with its
calls; an optimisation runs after them, on the proven program, so it never changes what the compiler tells the user.

```mermaid
flowchart LR
    B["MirBuilder.Build<br/>instances, types, statics"] --> S1["SourceRule.Held"]
    S1 --> CC["ClosureConversion.Run<br/>function values become words"]
    CC --> S2["SourceRule.Held"]
    S2 --> PR["Proving.Run"]
    PR --> P1["prove each function<br/>(FunctionProofs)"]
    P1 --> P2["judge requirements at calls<br/>(Requirements)"]
    P2 --> P3["warn on arithmetic claims left and arms<br/>that never run (Warnings, E0795, E0802)"]
    P3 --> P4["refuse narrowings left<br/>(Narrowings, E0840)"]
    P4 --> P5["remove proven checks"]
    P5 --> OUT["Proven: MirProgram, proofs,<br/>requirements, meetings"]
    OUT --> DE["Deciding.Run<br/>decided branches jump, blocks no path reaches go"]
    DE --> S5["SourceRule.Held"]
    S5 --> IN["Inlining.Run<br/>calls become copies of their callees"]
    IN --> S3["SourceRule.Held"]
    S3 --> FO["Folding.Run<br/>constants fold, constant branches jump"]
    FO --> S4["SourceRule.Held"]
    S4 --> RF["ReachedFunctions.Of<br/>functions no root reaches go"]
```

#### Closure conversion

- Responsibility: remove every function value from the MIR.
- Takes in: a `MirProgram` where a parameter of type `Fn`, and each one a lambda captures, arrives as one local of a
  closure type, and a call passes a `MirClosure`. Hands on: a `MirProgram` where a closure is the words it carries, each
  a hidden argument after the parameters.
- Decides: a local of closure type becomes one local per word it carries, and every later local moves up. A closure that
  carries nothing takes no local and no argument. A call through a parameter of type `Fn` runs the function the instance
  names, and passes the carried words.
- Never does: change what the program computes.
- Folder: `mir/ClosureConversion.cs`.

#### Proofs

- Responsibility: prove what the program's run-time checks claim, and remove the checks it proves.
- Takes in: a `MirProgram`. Hands on: `Proven` (`Program`, `Proofs`, `Requirements`, `Meetings`).
- Decides: facts flow forward over each function's blocks as intervals of integers (`Facts`, `Interval`, `Known`). A
  check whose claim the facts prove on every path is removed and its proof recorded. A claim a function cannot prove
  from its parameters alone becomes a `Requirement` on its callers. Each call is read with what is known of its
  arguments and meets the requirement (`Meetings`): proven, passed on to the caller's own callers, or left to a check at
  run time. A claim every call proves leaves its function. A loop's pass count is bounded by `Passes`. A branch the
  facts show one-way is marked with what its test answers, `MirBranch.Holds`, and a claim answered as a value that
  always fails is marked to fail, `MirFits.Fails`; the proofs read past each as the jump `Deciding` makes of it, and
  cut no block and write no jump.
- Reports: every arithmetic claim that stays is a warning (E0795). The first written arm of an `if` or a `match` that
  the blocks no path reaches lead to never runs, and is a warning (E0802), unless it runs in another instance of its
  function. A narrowing (`::<T>`) it cannot prove is a refusal
  (E0840), which stops the pipeline. When in doubt the check stays.
- Never does: claim more than it proves, or add a check.
- Folder: `proofs/`.

#### Deciding

- Responsibility: cut the code decided never to run.
- Takes in: `Proven.Program`. Hands on: a `MirProgram` where each branch marked with `Holds` is a jump along the edge
  it takes, each block ends at its first claim marked to fail with a jump to the block that answers it, and the blocks
  no path reaches any longer are gone, through `ReachedBlocks`, with the locals only they named, through `KeptLocals`.
- Runs when: every compile, as the proofs' removal of a check they prove does, so a function's frame is laid out over
  code that runs. Folding cuts through it too, once it marks a branch on two constants.
- Never does: decide anything itself. The proofs and folding mark each decision; this pass acts on it.
- Folder: `mir/Deciding.cs`.

#### Inlining

- Responsibility: run a callee's work in its caller's frame.
- Takes in: the decided `MirProgram`. Hands on: a `MirProgram` where each inlined call is a copy of its callee's body.
- Decides: a call is inlined when its callee is called from one place in the whole program, or is a small leaf, whose
  source makes no call and whose MIR holds at most `Inlining.Small` statements. Never a call of a root, of a function
  that recurses, or of an effect's operation, and nothing into a caller that recurses, whose every level would grow by
  the copy. Callees are inlined before their callers. The copy binds each parameter to its argument, and each return
  writes the call's destination and goes to the call's return block. Each copied statement and terminator keeps its own
  source id and adds the call's id to `Inlined`, the calls it came through; `SourceRule` holds every node to lie in its
  function or name the call that brought it there. A function no root reaches any longer leaves the program once the
  last optimisation ran, through `ReachedFunctions`.
- Runs when: `CheckedProject.Optimises`, the one option every verb's compile reads. Every compile sets it but a
  compiler test that does not ask for the optimisations with `# optimised`.
- Never does: change what the program computes, or what the proofs said of it: each check stays as the proofs left it.
- Folder: `mir/Inlining.cs`, over the rewrite every pass that moves locals or blocks shares, `mir/MirRewriter.cs`.

#### Folding

- Responsibility: compute before the program runs what the MIR shows is constant.
- Takes in: the inlined `MirProgram`. Hands on: a `MirProgram` with its constants folded.
- Decides: an integer or Bool local that is no parameter, that one statement writes with a constant and that is
  otherwise only read as a word is that constant at every read. A leaf over constants is its answer, by
  `FloorOperations.Fold`, when the answer holds the leaf's claim; a check of a constant that holds its claim goes; a
  branch whose test compares two constants is a jump. Rounds repeat until nothing folds, and after each the blocks no
  jump reaches and the locals nothing names leave the function. It runs after inlining, so a callee's branch on a
  parameter its caller passes as a constant folds in the caller's copy.
- Never does: decide dead code. A branch the checker's dead-branch rule leaves dead, by a known value or by a test of a
  type parameter in an instance, never reaches the MIR: `tomir` asks `KnownValues` and translates no dead branch. Nor
  does it fold a leaf that raises or whose claim fails over its constants: that leaf raises when it runs.
- Runs when: `CheckedProject.Optimises`, as inlining does.
- Folder: `mir/Folding.cs`.

#### The cuts every MIR pass shares

- `mir/ReachedBlocks.cs` cuts a function to the blocks its entry reaches, renumbered: deciding, once the proofs marked a
  branch one-way or proved a claim answered as a value, and folding, once it turns a branch into a jump.
- `mir/KeptLocals.cs` cuts a function to the locals a pass keeps, renumbered, and `mir/LocalUses.cs` counts how often
  each local is named and read, which decides them: deciding and folding.
- `mir/ReachedFunctions.cs` cuts a program to the functions its roots reach, renumbered, once the last optimisation
  that can drop a call ran.

### 2.10 Lowering to LIR

- Responsibility: say how the machine does it.
- Takes in: `Proven.Program`, a `MirProgram`. Hands on: an `IrProgram`: `Functions` (`IrFunction`), `Roots` (`IrRoot`),
  `Statics` (`IrStatic`), and the stub of each `RaiseKind` that nothing traps. It starts at every root at once, so a
  function is lowered once, whichever roots reach it.
- Decides: everything the target decides. Local i becomes `IrSlot` i. A place becomes an address mode from the layout
  layer's offsets and strides. A place an x86 address cannot express in one, such as a list slot at a word index, first
  takes the address of what it reaches so far into a temporary slot. The calling convention (`CallWords`): the first
  words go in argument registers and the rest in the caller's outgoing area. An integer check becomes a flag test after
  the operation (`Fitting`). Each root gets an entry (`RootEntry`) that the crt calls, and the stack its run needs
  (`StackAccount`).
- Never does: print text, or change what the program computes.
- Folder: `tolir/` (the lowering) and `ir/` (the LIR nodes: `IrInstruction`, `IrTerminator`, `IrMachine`, `IrFrame`,
  `IrTarget`).

For each function, `LirBuilder.Lower` runs these steps in order:

```mermaid
flowchart TD
    F0["MirFunction"] --> F1["lower each block:<br/>statements, then the terminator's operands,<br/>then the terminator"]
    F1 --> F2["register allocation<br/>the most-named scalar slots take registers"]
    F2 --> F3["frame layout<br/>slots left in memory get offsets"]
    F3 --> F4["IrFrame: bytes, offsets, passed,<br/>registers, locals"]
    F4 --> F5["jump threading"]
    F5 --> F6["MachineSelection:<br/>frame entry and exit, instructions,<br/>read-only data"]
    F6 --> F7["IrFunction: code as IrMachine lines"]
```

#### Register allocation

- Responsibility: choose which slots live in a register for the whole function.
- Takes in: the parameters, the lowered blocks, and which slots are floats. Hands on: a dictionary of `IrSlot` to
  `IrRegister`.
- Decides: the scalar slots `SlotUses` finds named most take the registers of their bank first, word slots the registers
  of `IrRegisters.Words` and float slots those of `IrRegisters.Floats`. Every other slot lives in memory: a value stored
  whole such as a list, a slot whose address is taken, and a scalar past the registers of its bank. A function saves
  each register it uses.
- Never does: split a slot's life. One slot has one home for the whole function.

#### Frame layout

- Responsibility: give every slot that lives in memory its own offset.
- Takes in: every slot with its `TypeLayout`, the locals the source names (`IrLocal`), the passed slots, the
  registers, and the outgoing area's size. Hands on: the `IrFrame` (`Bytes`, `Alignment`, `Outgoing`, `Offsets`,
  `Passed`, `Registers`, `Locals`), which `layout/` builds (`Layouts.Frame`). Its `Homes` are the locals that live in
  memory, which the frame table prints.
- Decides: the outgoing area sits at the frame's base, where the function writes the words its calls pass on the stack.
  Every slot it stores follows, each at its own offset, no two sharing one. A passed slot lies in its caller's frame and
  a register slot lives in a register, so each has no offset.
- Shape of the frame:

```mermaid
flowchart LR
    subgraph frame["Frame of one function, from its base up"]
        direction LR
        O["outgoing area<br/>words its calls pass on the stack"] --> N["named slots<br/>(locals the source names)"]
        N --> T["temporaries<br/>(address slots, scratch)"]
    end
    R["saved registers and return address<br/>pushed on entry"] -.-> frame
    I["incoming area<br/>(its caller's outgoing area)"] -.-> R
```

#### Jump threading

- Responsibility: make every jump land where it goes.
- Takes in: a function's lowered blocks. Hands on: the same blocks threaded, for instruction selection.
- Decides: a block with no instructions that only jumps passes its jump on to its own target. A block that only raises,
  with no log, sends the jump to the raise's stub. A block every jump goes past is dropped, but the entry stays.
- Never does: touch a block that logs before it raises. That block does work of its own.

#### Instruction selection

- Responsibility: make every choice of an instruction, a register, a code point or a piece of read-only data.
- Takes in: the threaded blocks and the `IrFrame`. Hands on: an `IrFunction` whose `Code` is `IrMachine` lines.
- Decides: the function's entry (`FrameSelection`: push saved registers, reserve the frame, store float registers, move
  each parameter into its slot) and its returns. A word in a register is read and written there. Any other word goes
  through `%rax`, a second operand through `%rcx` and a place's index through `%rdx`, none of which a slot takes. Each
  check jumps to its failure's destination. A float instruction is the one SSE instruction its format names. The bytes a
  raise logs and the float constants an SSE instruction reads become read-only data (`ReadOnlyData`).
- Never does: print. The emitter prints each line as it is.

#### Stack account

- Responsibility: count the stack each run needs.
- Takes in: the `MirProgram`, every lowered `IrFunction` with its frame, and the root entries. Hands on: one `IrStack`
  for each root.
- Decides: from the root, the chain of calls that takes the most bytes, with what the entry takes and what a call into
  the crt takes past it (`IrTarget.CrtBytes`). A recursion's frames count against its `rec<N>`, one count for each
  function of its cycle across its instances. The heaviest chain is found by an integer program (`HeaviestWalk`,
  `LinearProgram`, `Rational`). A program past `IrTarget.MostStackBytes` is refused at the function of the deepest
  chain.
- Never does: guess. A stack it cannot bound is refused, so every run's stack is known at compile time.

#### Static data

- Responsibility: turn each static object into the bytes it holds.
- Takes in: `MirProgram.Statics` and the `Layouts`. Hands on: `IrStatic` objects.
- Decides: each scalar at the offset the layout layer gives it, a list's occupancy bits as the layout writes them and
  each element at its slot, a record's fields at their offsets. Every byte no run names is 0, the padding included.
- Never does: choose an offset. The layout layer does.

#### Root entry

- Responsibility: make the function the crt's `_start` calls for a root.
- Takes in: the root's `MirFunction` and its symbol. Hands on: an `IrFunction` and its read-only data.
- Decides: the entry calls the root and answers the run's exit status. `main` answers the `Int` it returns. A test
  returns no word, and its run exits 0 once it returns. The entry is a function like any other, so it takes on the stack
  what its frame takes.
- Never does: run the program's code of its own.

### 2.11 Binary selection

- Responsibility: cut the program down to the one binary a root starts.
- Takes in: the `IrProgram` of every root, and one `IrRoot`. Hands on: an `IrProgram` with that one root.
- Decides: the functions a call reaches from the root, in the program's order, and of the static objects those the
  reached code reads: the program's own, the logs of its raises and its float constants. A call into the crt,
  `ck_syscall`, reaches no function of the program. `main`'s binary holds no test, and a test's holds no other test.
- Never does: change a function. It keeps or drops it.
- Folder: `tolir/Binaries.cs`.

### 2.12 Emitter

- Responsibility: print what LIR decided as assembly text.
- Takes in: the `IrProgram` of one root, from binary selection. Hands on: assembly text for GNU `as`.
- Decides: nothing. Each `IrMachine` line is one line of assembly. It prints the functions, the raise stubs, the static
  data (read-only unless a mock writes it), the stack size as the absolute symbol `ck_stack_bytes`, and the
  `FrameTable`, a section the loader never maps, which the inspector of a compiler test reads to find each local.
- Never does: choose an instruction, a register or a layout. It prints what the lowering gave it.
- Folder: `emitters/x86/`.

### 2.13 Assemble and link (a forgotten step)

- Responsibility: turn the assembly text into a binary.
- Takes in: the assembly, an output path. Hands on: a linked static ELF file.
- Decides: nothing about the program. `Toolchain` owns one scratch directory, in RAM under `/dev/shm` when it exists. It
  assembles the crt (`crt/ck_start.s`) once, then assembles the program and runs `ld` over both. The crt is `_start`,
  which maps and commits the run's stack, calls `ck_entry` and passes its result to `exit_group`, and `ck_syscall`.
- Never does: change code. A tool that fails is reported into the sink as an error with no place in a source file.
- Folder: `driver/Toolchain.cs`, `crt/`.

## 3. The ErrorSink and source ids

One `ErrorSink` serves a whole compile, from the lexer to the linker. Every layer reports into it, and none throws to
the user. The CLI and the IDE read it.

```mermaid
flowchart LR
    S1["any step"] -->|"Report / Refuse / Warn<br/>with a SourceId"| K["ErrorSink<br/>Diagnostic list"]
    S1 -->|"throws ReportedRefusal<br/>after reporting"| BD["Boundary.Run"]
    S2["a defect of the compiler<br/>(any other exception)"] --> BD
    BD -->|"report, at the node worked on"| K
    K -->|"Resolve(SourceId)"| SM["SourceMap<br/>file, span, text"]
    SM --> R["DiagnosticRenderer<br/>file:line:col, code, message,<br/>source line and help"]
    R --> U["the user"]
```

- A `SourceId` is an opaque number that names a place. The `SourceMap` hands out ids, one per distinct span of one file,
  counting from 1. The default id names no place.
- Every AST node, HIR node, MIR node and LIR node carries a `SourceId`, handed on at each lowering. So no later layer
  needs an AST type to point at the source. `SourceRule` holds each MIR and LIR program to it as the driver builds it: a
  node that was never stamped is a defect of the compiler.
- A `Diagnostic` has a `DiagnosticKind`, an optional `SourceId`, an optional code, a message and a help text. The kinds:
  `Program` (the program's fault), `Compiler` (a defect of the compiler) and `Warning` (the program's, and it fails
  nothing). The sink holds every distinct diagnostic at a place, and drops only an exact duplicate.
- `sink.Within(id, work)` marks the node a step is working on. A defect with no place of its own is reported at that
  node. `Boundary.Run` wraps each phase: a `ReportedRefusal` after a report becomes a null result, an `IOException` is
  reported as an error with no place, and any other exception is reported as a defect at the marked node.
- `sink.Failed` is true when any diagnostic is not a warning. The driver reads it between phases.

## 4. A worked example

The program is `tests/cktest/fn_with_a_fn_parameter_passed_as_a_fn_runs.cktest`. Its `Main.ck` is:

```
mod Main

fn give(n: Int) -> Int = n + 1

fn twice(f: Fn(Int) -> Int) -> Int = f(f(3))

fn use(h: Fn(Fn(Int) -> Int) -> Int) -> Int = h(give)

fn main() -> Int = use(twice)

test fn runs() -> Unit {
  let returned: Int = main();
}
```

Every output below is real. The warning lines go to stderr and the rest to stdout; both are shown. I split the test's
two pages into a project directory `ex` and ran each verb on it. The stdlib is `tests/stdlib`, passed as `--stdlib`.

No verb prints the MIR or the LIR. `ckc` has these verbs: `check`, `build`, `run`, `test`, `memory`, `binary`, `flow`,
`hir`, `roundtrip` and `invariants`. The MIR and the LIR show only through what they decide: `flow` (proofs), `memory`
and `binary` (layout and the stack) and the machine code of the built binary.

### Source to AST

```
$ ckc roundtrip ex/Main.ck
roundtrip: ex/Main.ck is exact
```

The lexer and the parser built a tree that prints back to the exact bytes of the file.

### HIR

```
$ ckc hir ex
mod Main
fn give(n: Int) -> Int { (n + 1) }
fn twice(f: Fn(Int) -> Int) -> Int { f(f(3)) }
fn use(h: Fn(Fn(Int) -> Int) -> Int) -> Int { h(give) }
fn main() -> Int { use(twice) }
test fn runs() -> Unit { let returned: Int = main(); }
mod Project
const name: String = "fn_with_a_fn_parameter_passed_as_a_fn_runs";
const deps: List<String> = [];
```

Each `= value` body is now a block. The `+` is an operator application, not yet a call. `--spans` adds the span of every
node. These are the first three lines:

```
$ ckc hir ex --spans
@1:1-14:1 file ex/Main.ck
@1:1-1:9 mod Main
@3:1-3:31 fn give@3:8-3:23 @3:8-3:16 (@3:9-3:15 n: @3:12-3:15 Int) -> @3:20-3:23 Int @3:24-3:31+braceless { @3:26-3:31 (@3:26-3:27 n + @3:30-3:31 1) }
```

### Name resolution

`--symbols` prints what the resolver wrote into each name's slot. These are the first eight lines of the real output:

```
$ ckc hir ex --symbols
Main.ck:1:5 Main -> module Main
Main.ck:3:4 give -> function give Main.ck:3:4
Main.ck:3:9 n -> parameter n Main.ck:3:9
Main.ck:3:9 n in function give Main.ck:3:4
Main.ck:3:12 Int -> alias Int Types.ck:17:6
Main.ck:3:20 Int -> alias Int Types.ck:17:6
Main.ck:3:26 n -> parameter n Main.ck:3:9
Main.ck:3:28 + -> operator infix + stdlib/Operators.ck:78:16
```

The `n in function give` line says the parameter is owned by `give`. The `n` at 3:26 points back at the parameter
declared at 3:9. The `+` points at the operator the stdlib declares at `stdlib/Operators.ck:78:16`.

### Check, then the proofs

```
$ ckc check ex
ckc: ex is clean
ex/Main.ck:5:38: warning[E0795]: `n + 1` in `give` may overflow `i64` by the values `f(f(3))` passes, and the program crashes at run time if it does
```

`check` runs every step through the lowering into LIR. The warning comes from the proofs. `flow` shows the claims:

```
$ ckc flow ex
give 3:26 n + 1 fits -9223372036854775808 to 9223372036854775807  checked at run time
give requires n + 1 fits i64
twice<give> 5:40 f(3) for give requires n + 1 fits i64  proven: the value is 4
twice<give> 5:38 f(f(3)) for give requires n + 1 fits i64  checked at run time
ex/Main.ck:5:38: warning[E0795]: `n + 1` in `give` may overflow `i64` by the values `f(f(3))` passes, and the program crashes at run time if it does
```

- Line 1 is a claim: the check in `give` that `n + 1` fits an `i64`. `give` cannot prove it from `n` alone.
- Line 2 is the requirement `give` puts on its callers.
- Line 3 is a call that meets it: `f(3)` passes 3, so the sum is 4 and the call proves the claim.
- Line 4 is a call that does not: `f(f(3))` passes what `give` answered, which the proofs know nothing of. So the check
  stays, and the warning is reported at that call.

The names `twice<give>` are instances. `twice` takes a parameter of type `Fn`, and the call `use(twice)` passes it
`give`, so the MIR holds one function for that pair. `use<twice>` is the same for `use`.

### Memory

```
$ ckc memory ex
IntegerBound::Overflow  size 0  align 1
IntegerBound::ShiftPastWidth  size 0  align 1
IntegerBound::DivideByZero  size 0  align 1
IntegerBound  size 1  align 1   tag u8 @0, IntegerBound::Overflow @1 (0), IntegerBound::ShiftPastWidth @1 (0), IntegerBound::DivideByZero @1 (0)
runs.returned: Int       size 8  align 8
fn main   size 0  align 1
fn runs   size 0  align 1   runs_returned Int in register
fn use<twice>  size 0  align 1
fn twice<give>  size 0  align 1
fn give   size 0  align 1   give_n Int in register
stack     119 B   entry 16, fn main 16, fn use<twice> 16, fn twice<give> 24, fn give 24, crt 23
```

The first lines are type layouts, which `layout/` answers. A data type holds its tag first, then its case. The `fn`
lines are the frames of the LIR the binary is emitted from. Every local of this program lives in a register, so every
frame holds no byte. The `stack` line is the stack account: the deepest chain of calls. Each function's number is its
saved registers and return address, 8 bytes each. The crt's 23 is what a call into it takes.

`ckc binary ex` builds the program and reads `ck_stack_bytes` back from the binary's symbol table:

```
$ ckc binary ex
stack     119 B   ck_stack_bytes, absolute
ex/Main.ck:5:38: warning[E0795]: `n + 1` in `give` may overflow `i64` by the values `f(f(3))` passes, and the program crashes at run time if it does
```

### Emitter and linker

`ckc build ex -o prog` writes the binary. Disassembling it with `objdump -d` shows what the instruction selection chose
and the emitter printed. These are the functions of the program, as they stand in the binary:

```
ck_Main.main:
  push   %rbx
  call   ck_Main.use<ck_Main.twice>
  mov    %rax,%rbx
  mov    %rbx,%rax
  pop    %rbx
  ret

ck_Main.twice<ck_Main.give>:
  push   %rbx
  push   %rbp
  mov    $0x3,%rdi
  call   ck_Main.give
  mov    %rax,%rbx
  mov    %rbx,%rdi
  call   ck_Main.give
  mov    %rax,%rbp
  mov    %rbp,%rax
  pop    %rbp
  pop    %rbx
  ret

ck_Main.give:
  push   %rbx
  push   %rbp
  mov    %rdi,%rbx
  mov    %rbx,%rbp
  add    $0x1,%rbp
  jo     <raise stub>
  mov    %rbp,%rax
  pop    %rbp
  pop    %rbx
  ret
```

- Every local lives in a register, which the register allocation chose. No frame is reserved.
- No closure exists. `use` and `twice` were specialised, so the calls through `Fn` became plain calls of `give`.
- `give` keeps its overflow check, `jo`, because one of its callers could not prove the claim. The flow output said so.
  The check jumps to the stub of its raise, which the selection placed after the function's code.

### Run and test

```
$ ckc run ex
ex/Main.ck:5:38: warning[E0795]: `n + 1` in `give` may overflow `i64` by the values `f(f(3))` passes, and the program crashes at run time if it does
ckc run: build 512 ms, run 0 ms, exit 5

$ ckc test ex
ok    ex::runs
tests: 1 passed, 0 failed
```

`main` returns 5: `give` adds 1 twice to 3. The exit status of the program is that 5. The `test fn runs` is a root of
its own and gets its own binary.

### An error with its place

Changing `give` to `n + true` gives an error from the checker. The same verb with `--verbose` shows the source line:

```
$ ckc check bad --verbose
bad/Main.ck:3:28: error[E0728]: `+` goes through `Add`, and no impl of `Add` takes Int and Bool

3 | fn give(n: Int) -> Int = n + true
  |                            ^

Write operands of one type that the stdlib implements the trait for, converting one with `::` if needed.
```

The checker reported it at the `SourceId` of the `+` token. The sink resolved the id to the file, the line and the
column.

## 5. Glossary

Terms are in alphabetical order.

- **address mode**: how an x86 instruction names a memory operand: a base, an index, a scale and a displacement. A place
  becomes one in LIR.
- **alias**: a name for another type. `Int` is an alias of `i64`. Aliases share the id of the type they name.
- **AST**: abstract syntax tree. What was written. `SourceFile` and the nodes in `parser/ast/`.
- **bank**: a class of registers. The word bank holds integers, Bools and addresses. The float bank holds f32 and f64.
- **basic block**: a run of straight-line statements ended by one terminator. `MirBlock` and `IrBlock`.
- **binary**: the linked ELF file a run starts from. It starts at one root and holds only what that root reaches.
- **bound**: the limit a loop (`while<N>`) or a recursion (`rec<N>`) counts to. Passing it raises.
- **Boundary**: the driver's edge around each phase. It turns a refusal or a defect into a null result and a report.
- **call graph**: every call the checker read, found by caller and by callee. It decides which instances exist
  (`CallGraph`).
- **calling convention**: where the values of a call travel: the first words in argument registers, the rest in the
  caller's outgoing area (`CallWords`, `IrTarget`).
- **capacity**: the number of slots a list holds, its `n` in `List<T, size: n>`. A list is stored inline at its capacity.
- **check (run-time)**: a statement that tests a claim while the program runs and raises when it fails (`MirCheckFits`,
  `MirCheckBound`, or a leaf's own check).
- **checker**: the step that types the program and settles what it means. `checker/`.
- **claim**: what a check asserts, such as "`a + b` fits an `i64`". The proofs try to prove each claim.
- **closure**: a function value together with the locals a lambda captures. `MirClosure` before closure conversion.
- **closure conversion**: the MIR pass that turns each closure into the words it carries, passed as hidden arguments.
- **code point**: a named address inside a function's code, which takes no byte. A function's entry and each of its
  returns are code points, where the inspector pauses a test.
- **coherence**: the rule that no two impls hold one key, a trait at the same types. `TraitRoster` checks it as each
  impl is added.
- **config**: `config.dev.ck`, one value for one environment: the provider of each effect and the actors the
  Supervisor starts, as section 2.4 shows.
- **crt**: the hand-written runtime, `crt/ck_start.s`. It holds `_start` and `ck_syscall`. It is not a libc.
- **data type**: a type of variants, stored as a tag and then the case. `ConcreteData`, `DataLayout`.
- **dead branch**: a branch of an `if` or `match` whose condition or subject is known. It lowers to nothing.
- **defect**: a diagnostic of kind `Compiler`: the compiler reached a state it should never reach.
- **desugar**: rewrite sugar into core forms. The HIR builder does it.
- **diagnostic**: one error or warning, with a kind, a place, a code, a message and a help text.
- **distinct type**: a newtype with the representation of the type it names, such as `Decimal<places: p>`.
- **effect**: a declared set of operations a function may use, written in its effect row. It is a contract.
- **effect row**: the effects a function names after its parameters. The checker holds it to the effects the body uses.
- **ELF**: the executable file format on Linux. `ld` writes it.
- **emitter**: the step that prints LIR as assembly. It decides nothing.
- **entry (of a function)**: the code point where a function's frame is entered, its registers saved and its frame
  reserved, before its first block.
- **ErrorSink**: the one place every error of a compile goes.
- **fact**: what the proofs know of a local at one point of a function, as an interval. `Facts`.
- **Floor**: the stdlib's lowest layer, `Floor.ckh`, which declares the machine leaves.
- **frame**: the bytes a function takes on the stack: an outgoing area, then its slots that live in memory.
  `IrFrame`, which `layout/` lays out. Not to be confused with `tomir/Frame.cs`, the state of one function while it is
  built.
- **FrameTable**: a section of the binary the loader never maps, which names where each local lives. The inspector of a
  compiler test reads it.
- **function value**: a value of type `Fn(...) -> ...`. Closure conversion removes it from the MIR.
- **glyph**: the characters of an operator or a structural symbol, such as `->`.
- **guard**: what a `where` clause gives a type parameter: a union of types or a set of traits (`TypeGuard`).
- **header**: a `.ckh` file, a module's public surface. A function in it is a signature, and the body is elsewhere.
- **hidden argument**: a word a call passes that the source does not write: a closure's captured word or a recursion's
  level count.
- **HIR**: high-level IR. What the program means: desugared to core forms, names resolved, types checked.
- **home**: where a local that lives in memory lies. `IrHome`.
- **impl**: an implementation of a trait for a type. `HirImpl`.
- **in place**: a self-call whose answer is the function's answer. It overwrites the parameters and jumps back to the
  start, and takes no new frame.
- **incoming area**: the words a function's caller passed on the stack. It is the caller's outgoing area.
- **inspector**: the part of the compiler test runner that pauses a built binary and reads its real memory, to compare
  it with what the test expects.
- **instance**: a function at the concrete types it runs at, and with the functions passed to its `Fn` parameters.
  `FunctionInstance`. A lambda has instances too. Two instances are one when all of these are equal.
- **instruction selection**: choosing the machine instruction, register and code point of each LIR line.
  `MachineSelection`.
- **interval**: the integers from `Lo` to `Hi`, both included, that a local may hold at a point. `Interval`.
- **IR**: intermediate representation: a program between the source and the machine. CkLang has the HIR, the MIR and the
  LIR.
- **jump threading**: making each jump land at its final target. The last pass over a function's blocks.
- **known value**: what the compiler knows of a value before the program runs: an integer, a variant or a type.
  `KnownValues`. No float is ever known.
- **layer**: one folder of `src/CkLang.Compiler`, with one job. It names only the layers before it.
- **layout**: what a type is in memory: size, alignment, field offsets and strides. `layout/`.
- **leaf**: a Floor operation over its operands at one integer format, such as `iadd`. `MirLeaf`, `IrLeaf`. A machine
  leaf is a primitive type that `Floor.ckh` declares (`HirLeaf`).
- **level**: one round of a recursion. `rec<N>` bounds the levels that run at once.
- **lexer**: the step that turns text into tokens.
- **LIR**: low-level IR. How the machine does it: slots, registers, frames, the calling convention and selected code.
- **list**: a bounded array, `List<T, size: n>`, stored inline: occupancy bits first, then `n` element slots.
- **local**: a named or temporary value of a function. `MirLocalDeclaration`, then an `IrSlot` in LIR.
- **lowering**: turning one representation into the next. HIR to MIR is tomir, MIR to LIR is tolir.
- **meeting**: how one call meets one requirement of its callee. `Meetings`.
- **MIR**: mid-level IR. What the program does: control flow over typed values, with no byte offsets.
- **mock**: a provider's stand-in, in a `mock { ... }` block in the provider's file. A test's run calls it in place of
  the provider. Its state lives in static data.
- **module**: `mod Name`. A file's unit of naming.
- **monomorphization**: building one function for each concrete instance of a generic one. Here `MirBuilder` does it,
  from the instances the checker's call graph found.
- **name resolution**: settling what each name refers to, before types are known. `resolve/`.
- **narrowing**: a coercion `value::<T>` into a type that may not hold the value. The proofs must show it fits, or it is
  refused with E0840.
- **newtype**: a declared type with no body of its own, whose traits come from impls (`HirNewtype`), or a distinct type.
- **occupancy bit**: the bit per slot a bounded list stores first, to say whether the slot holds an element.
- **open symbol**: a symbol a name holds when only types can settle it. It lists what the name may be, and the checker
  closes it.
- **operator**: a glyph that the stdlib declares in `Operators.ck`, with a fixity and a precedence, and a trait it
  calls.
- **operator table**: the operators `Operators.ck` declares, with fixity and precedence. It drives the lexer and the
  parser. `OperatorTable`.
- **outgoing area**: the words a function's calls pass on the stack, at the base of its frame.
- **parser**: the step that turns tokens into the AST.
- **pass**: a step over one representation. A MIR pass is `ClosureConversion`, the proofs, `Deciding`, `Inlining` or `Folding`.
- **phase**: one run of a pass over the HIR, whose slots are written and then sealed (`HirPhase`). The driver also
  measures a named phase of its own (`PhaseNames`).
- **place**: where a value lies. In MIR, a local and the steps that reach into it (`MirPlace`). In LIR, an address mode
  (`IrPlace`, `IrLocation`).
- **precedence climbing**: the way the expression parser reads infix operators: it reads an operand, then takes each
  operator that binds tighter than the one before.
- **proof**: the fact that shows a claim holds, such as "the value lies in 0 to 1998 by the test `a >= 0`".
- **provider**: a module that answers the operations of an effect, `mod StdioConsole provides Console`.
- **raise**: the run-time end of a program for one `RaiseKind`, such as `IntegerOverflow`. Nothing traps it yet.
- **raise stub**: the code a raise jumps to, one per kind. It exits with `ExitStatus.UntrappedRaise`.
- **reach**: the most a value may take on the target: every size and offset in it must be a number the target's
  addresses hold. `IrTarget.Reach`.
- **rec<N>**: the bound on a recursive function. N counts the levels of recursion, whether in place or stacked. A
  recursion without it is refused. It travels as hidden level counts in the MIR.
- **record**: a struct type. Fields keep source order and take natural alignment.
- **refusal**: an error that stops a step on one tree. It is reported into the sink. The checker abandons the tree and
  goes on with its next step, and the resolver keeps the project for the check. In every other phase it stops the phase:
  the pipeline stops, as for a parse error, a refused narrowing (E0840), a type past the reach or a stack past its
  limit.
- **register allocation**: choosing which slots live in a register. `RegisterAllocation`.
- **requirement**: a claim a function cannot prove from its parameters alone, which its callers may prove.
  `Requirement`.
- **root**: a function a run starts at: `main`, then each `test fn`. Each root has a binary of its own.
- **root entry**: the function the crt's `_start` calls for a root. It calls the root and answers the run's exit status.
  `RootEntry`.
- **round trip**: the AST printing back to the exact file.
- **saved register**: a register a function pushes on entry because a slot of its own lives there. The caller finds it
  unchanged on return.
- **seal**: the end of a phase over the HIR. Before it, a slot may be written once and not read. After it, the slot may
  be read and not written. A sealed slot is one of a sealed phase.
- **slot**: in the HIR, a `Slot<T>` on a node that one pass writes once. In LIR, an `IrSlot`, one value in a frame.
- **source id**: an opaque `SourceId` that names a place in the source. Every node carries one.
- **SourceMap**: the places of every source file a run reads. It hands out each `SourceId` and resolves it back.
- **span**: a half-open range of offsets in one file. `TextSpan`, `HirSpan`.
- **SSE**: the x86 instruction set for floats. A float instruction is the one SSE instruction its format names.
- **stack account**: the count of the stack each run needs, along its heaviest chain of calls. `StackAccount`.
- **static**: an object of static data, which the program holds once: a constant stored in bytes or a field of a mock's
  state. `MirStatic`, `IrStatic`.
- **stdlib**: the standard library, read from `tests/stdlib`. It declares the primitive types and the operators.
- **step**: in the checker, one unit of `Checking.Steps()`. In a place, one move into a value (`MirStep`).
- **symbol**: what a name refers to, written into its node by the resolver. `Symbol`.
- **tag**: the first bytes of a data or union value, which say which case it holds.
- **temporary slot**: a slot the lowering adds after the locals', such as one that holds an address a place needs.
- **terminator**: the statement that ends a block: `goto`, `branch`, `call`, `return` or `raise`.
- **test fn**: a function that is a root of its own. It passes when it returns.
- **tolir**: the lowering from MIR to LIR, and the folder that holds it.
- **tomir**: the lowering from HIR to MIR, and the folder that holds it.
- **trait**: a set of method signatures and fields. A type gets a trait through an `impl`, which fixes the value of each
  field. A trait is the type of a function's parameter alone, which stands for a type parameter the trait guards.
- **trait field**: a value parameter a trait declares, as `size` of `Collection`, of every type that implements it.
  Each impl fixes it, `{ size: n }`, and a parameter's type reads it, `C<size: n>`, through its trait, `Foo::x`, where
  two traits of the type declare the name. A type parameter of a function the trait guards holds each field as a value
  parameter of the function, which each call pins and passes on. It takes no byte of the value. `TraitFieldSymbol`,
  `FieldRead`.
- **trivia**: whitespace and comments. They ride on the token after them.
- **type table**: the one `TypeTable` of a program's concrete types, each with an id (`TypeId`). Built by tomir, owned
  by the MIR program, read by layout and tolir.
- **union**: a type of one of several types, `A or B`. A union value stores its tag first, then its case. `UnionType`.
- **value parameter**: a value a type takes, known when compiling: a number, such as `n` in `List<T, size: n>`, or a
  variant of a data type whose variants carry nothing. Written `part: value`, as `String<size: n>`; only where a type is
  set and has exactly one value parameter may the value stand alone, as `String<16>` of a `let`'s type. A fresh name
  that stands alone in a parameter's type binds it, and instances pin it. A body reads it as the constant its instance pins, a
  number or a variant.
- **warning**: a diagnostic of kind `Warning`: the program builds, and what it does there may fail at run time.
- **word**: the one unit values are counted in, 8 bytes. The widest integer formats, a scalar local's slot, and what a
  `push` or `call` takes on the stack. `Word`.

## 6. Where the code differs from the layer rules

Each item says what `CLAUDE.md` or the graph says, and what the code does.

1. Two optimisations sit outside MIR passes. The proofs pass removes unreachable blocks and turns one-way branches into
   jumps, inside its one pass. `JumpThreading` runs in `tolir/`, as a step of the lowering to LIR.
2. The proofs pass is an analysis, a transform and a judge in one. It removes checks, and it also reports warnings
   (E0795) and refuses narrowings (E0840), which stops the pipeline. A refusal after the checker sits in a MIR pass.
3. `tomir/` reads the `Lexer`'s `Token` through a member of a HIR type (`HirApply.Operator`), a layer that
   `check-layers.sh` does not list in tomir's narrower `ALLOWED` set (`Foundation Hir Checker Mir`). The script's own
   comment states this reach and does not close it. It breaks no order rule in `CLAUDE.md`, because the lexer is before
   `tomir/`.
