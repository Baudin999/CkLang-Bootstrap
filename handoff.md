# Handoff: the rewrite of ckc, 2026-10-07

Read this, then walk the graph: `brain walk project:order-control-data`, `project:formal-proofs`,
`project:unions-over-records`, `project:imperative-regions`, `project:cka-facts-migration`.
Every ruling below is in the graph in the owner's words (`--named-by user`); the brain's own calls are `claude`.

## Where the code is

- Branch `visitors` (checked out) holds all of today's work on top of `rewrite`. It is NOT merged.
  Merge it into `rewrite` once `scripts/test.sh` is fully green.
- Gate on `visitors`: build, layers, owners, round trip and all 168 cktests green; cka red with 39 violations
  (see "Open" below). Every slice kept every other cktest output byte-identical.
- The owner's cka (~/.cargo/bin/cka, repo ~/Projects/CkNavarone) now states facts, not counts: LCOM4,
  function-cohesion, scattered-concept, hubs, cycles, hidden-parameters, data-clumps, change-coupling. No method,
  interface-member, complexity or length limits. `src/architecture.toml` follows it (0b087379).

## Delivered today (all on `visitors`)

- The dead-branch rule is one rule, `KnownValues.Picks` over a `Choice` record; an unfiltered comprehension has
  a known-true condition.
- cka LCOM4 fixed (leaves link callers, `Accept(this)` is a call), then count rules removed by the owner.
- The fold: checker, lowering and parser are each ONE recursive visitor (TypeChecker, FunctionLowering,
  ExpressionParser). No lambda back-edges, no `!` forward references. Why: an outside review showed the small
  classes were one visitor cut into pieces with closures as glue that cka could not see.
- `data` (union over records, `data Shape { | Circle { r: Int } | Square { side: Int } }`), generic data and
  `Option<T>` in tests/stdlib, layout tag-first, bare variants in typed slots, the slot type reaching if branches.
- Lambdas (`n => …`, `(a: Int) => …`, `Fn(Int) -> Bool` parameters, read-only closures, never stored, no function
  pointers: one specialization per lambda). Named functions passed as Fn, effects carried by the passer.
- `match`: value and statement, arms written like lambdas but running in place, patterns `Some(v)`,
  `Rect { w, h }`, paths, `_`, typed whole-value bindings `| n: Shape =>`, `| sq: Square =>`, a bare name is
  always a variant (a typo gets "did you mean"), exhaustive, unreachable arms refused.

## Open, for the owner

1. cka on `visitors` (39 violations). The owner handles the cka side himself: the 3 suspected false positives
   (`project:cka-fp-lcom4-primary-ctor`, `cka-fp-method-group`, `cka-fp-recursive-ast`), the AST data clumps and
   the syntax-and-check change coupling. The design findings are RULED and ready to build, one slice each:
   - Lowering's names (`project:fn-param-names`, `project:param-table-not-context`): a parameter is named
     function plus parameter, `double_n`; unique because without recursion a function is never active twice.
     One compile-time table says what each means: a substituted value (`double(10)` is `10 + 10`, no slot) or
     the slot `double_n` for a costly argument. No context save and restore. Only `rec<N>` adds depth
     (`project:rec-adds-depth`). This removes CallScope's hidden parameters and FunctionLowering._captured.
   - Types (`project:type-facts-and-visitors`): a fact lives on its own type (`IntegerType.Signed`), no flags
     on the base type; per-kind work goes through `ICkTypeVisitor`, so a new type kind breaks every visitor
     that does not handle it. Replaces the scattered `is IntegerType` / `is ListType` / `is DataType` checks.
     Item kinds likewise get one item visitor.
   - Parameter groups (`project:name-real-clumps`): name a group only when it means one thing in a sentence:
     `EmitTarget(AsmWriter, Addresses)` for the emitters, the checker's working state (program plus scopes).
2. The last whole-branch review's findings (graph `project:visitors-review-*`): three copies of writing a valued
   block (`Answered` misses the local-as-destination rule), variant paths resolved twice, small duplicates.
3. Ruled but not built: `mut l with 12`, `mut p { … }`, `mut { … }`, `mut for`, unused `mut` refused
   (`project:imperative-regions`); lenses and multi-field update (`project:multi-field-update`,
   `project:stored-path-rule`); value parameters `greet<N: Int>` (`project:value-parameter-marked`); lossy
   conversions are named (`project:lossy-is-named`); recursion allowed under `rec<N>`, rings for tail calls,
   unrolled by a factor (`project:recursion-allowed`); the integrity check and conclusive tests with `#name`
   proof references (`project:formal-proofs`); `true`/`false` literals must absorb `TrueExpression`.
4. Next in the owner's order after data, lambda and match: generic guards (`where T is …`), the integrity check,
   then `reading_files`.

## How we work (it worked again)

- The owner designs in conversation; every ruling goes to the graph at once, in his words. Use `brain update`
  for corrections, `brain supersede` only when he changed his mind.
- One worker at a time (dying CPU), with a narrow prompt carrying the area's past and the rulings; it stops on
  design questions. Verify its commits before telling the owner.
- After each slice a fresh read-only reviewer asks: implemented twice? what can go? well structured?
  Its findings are the next slice.
- A gate that pushes code into a worse shape is a tool bug: fix the tool (cka), never contort the code, never
  loosen the contract to pass.
- Inference: single pass only (1st generation: in the statement; 2nd: one hop). Sub-10 ms compiles.
