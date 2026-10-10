# Handoff: the rewrite of ckc, 2026-10-10

Range: `6a29b066..480cdb80`, 52 commits. The cktests went from 448 to 504.
Work continues on branch `rewrite`. `visitors` is merged into it and deleted.

## What was done

### How we worked

- One worker built one slice at a time.
- After each slice a fresh read-only checking agent reviewed it. Its findings were fixed before the next slice.
- cka was ignored on the owner's word.
- Gate green means: build, layers, owners, round trip, the hir leg and every cktest pass.

### The HIR layer

A layer between parser and checker, in `hir/`. Its own AST visitor builds it for every load, the stdlib's units and
the project in one program. Nodes live in `hir/nodes`, symbols in `hir/symbols`.

- `68180dae` the layer and its visitor. `37676dc4` every compile builds its own HIR.
- `351edb51` closed sum types built by constructors, nested spans, a spans print.
- `78900118` every node lists its children.
- `af0d5089` a let and a const share one binding. `294c3022` an operator's `if` builds nothing else of Operators.ck.
- `15e5da06` a parameter is one of six kinds, each holding the slots its role needs.
- `89a73310` a bare pattern is a discard or a case. `2b5e6b6b` a record and a variant are two nodes.
- `2242dc45` a const holds its own name, type, value and symbol slot.
- `fb3bf24c` a leaf's attribute is a literal. `144e8bdf` an effect row holds `HirEffectName` entries.

### Slot<T>

- `9416dfc2` a pass writes what it settles into write-once slots on HIR nodes, with no side tables.
- `6efcea99` a phase is minted and sealed by its program, and every slot is one its node lists to that phase.

### The resolver pass

`resolve/`, its own layer after `hir/`. It resolves every name of the HIR before the checker runs.

- `263edc30` a closed `Symbol` hierarchy, and a resolver slot on every node that bears a name.
- `0c2e27e5` the pass. `617a3ea0` each declaration holds its one symbol, and every name points at it.
- `f8c72a25` a trait call's path settles to its method. `8257eb2a` an open symbol, for a name only types can settle,
  lists one candidate at least.
- `003f6ef2` each local and lambda holds its owner, and each lambda what it captures.
- `c433b618` the closed `OwnerSymbol` hierarchy: a function, a method, an operator, a constant or a leaf.
- `730ca7a3` one bind-once mechanism binds every parameter list. `f9eeb7d2` an operator's witness is bound outside
  its parameters' scope.

### The invariants

Every cktest and `ckc invariants` hold a project to one set, `driver/Invariants.cs`.

- Span rule, `78900118`: every node lies in the node that holds it.
- Slot rule, `6efcea99`: every slot is one its node lists.
- Identity rule, `617a3ea0` and `511d3ea7`: every name points at the one symbol its declaration holds.
- Owner rule, `619ecfc5`: every local and lambda is owned by the symbol its enclosing declaration holds.
- `4cf2bcdd` the one set, shared by `ckc test` and `ckc invariants`.

### The agreement leg

`driver/Agreement.cs` holds the resolver to the AST checker on every name, the stdlib's included.

- `421a47aa` the leg. `5de00928` every name the checker binds. `dd4969ec` every lambda's captures.
- `fbbae60d` no open symbol where the checker settles a name by the scope alone. `67b4a033` every owner.

### Tooling and refusals

- `40652f75` `ckc hir` and the `hir` expectation. `351edb51` `--spans`. `234b6f79` `--symbols`.
- `f999e525` and `9012d397` E0305: a parameter list declares each name once, in the stdlib too.
- `da3d98b9` a `check --verbose` expectation pins a refusal's help.

## The owner's rulings

- "Checking is done OVER the HIR, the HIR is NOT a repurpose of the checker."
- The HIR is created through its own visitor.
- The resolver is a separate pass over the HIR.
- Passes write into write-once slots on HIR nodes, with no side tables.
- "Do it correctly or don't do it. Do not fear the rewrite, fear rot if we do not rewrite."
- cka is ignored for now.
- After every worker, a fresh read-only checking agent reviews, and its findings are fixed before the next slice.

## Next: the checker port

In this order. Each step keeps the gate green.

1. Build a check pass over the HIR beside the old AST checker. It fills type slots for declarations first, under a
   type-agreement leg that maps HIR to AST by span.
2. Port the bodies under that leg, comparing types plus refusals, code and span.
3. Close open symbols in a `Settled` slot of the check pass. The resolver's symbol slots are sealed.
4. Move lowering, flow and layout onto the HIR slots, keeping IR and asm byte-identical. Today they read
   `CheckedProgram`'s 17 NodeTables keyed by AST.
5. Delete the AST checker, BoundNames, Agreement, NodeTable and the parser-side desugaring: `&&` and `||` through
   `OperatorDecl.Apply`, and the comprehension's tokenless `true`.

## Open questions for the owner

Both block step 2. Each carries the brain's recommendation.

1. Does the checker report one refusal or all? Recommended all, in source order, with an unresolved symbol as a
   silent error type. Cktests keep pinning the first.
2. Can stdlib code see project types, traits and variants? Today it can, in both checker and resolver.
   Recommended no.

## Known gaps

- tests/corpus is empty, and both examples fail to parse: `actor`, and `test` inside a block. The hir leg holds 0
  programs to the invariants and says so.
- Constants are not bound in module scope. This is the old queue item.
- `resolve/ItemNames.cs` `Row` guards a bare row entry with `{ Arguments: null }`. No source reaches a bare entry
  with type arguments: the parser reads `<…>` on a segment only before `::`, `::<` or `(`, and none may follow a
  row entry. Removing the guard keeps the gate green, so no cktest can pin it today.
- Leftovers from earlier sessions remain: the `worktree-agent-*` worktrees, `worktree-console-stdlib`,
  `merge-stage`, `wip_v2`, and the stash `slice7-wip`.
