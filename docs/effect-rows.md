# Effect rows — the law

> Core law RATIFIED (owner, 2026-08-13, questions.md #3): "Every effect
> needs to be declared on the fn. You cannot use Log without the Log
> effect. Every declared row must be used in the function." [PROPOSED]
> still marks the two unruled points.

**The row law — LOCKED (2026-05-27).** A function's `effect` row equals the
set of effects it incurs **directly**. Transitive effects are inferred by the
effect graph and never restated. The invariant is two-sided and both sides
are errors: **E0413** for under-declaring, a reserved **E05xx** for
over-declaring. A row is not documentation; it is a checked signature fact.

**Incurrence is syntactic and position-independent.** A body incurs `X` iff
it contains a direct incursion of `X`: an operation call `X::op(…)`, or a
raise of a marker effect (`Panic::raise` deep inside a `match` arm incurs
`Panic` exactly as it would at the top of the body). Control flow, guards,
and reachability play no part — the row answers "can this fn touch X",
not "will it this run".

## The model — why rows exist (owner, 2026-08-13)

An **effect is the outside**: a side-effect surface. The application is
**shielded** — the outside must not fall into the program. Exactly two
things may cross the shield inward:

1. **An error.** A side effect can fail; the failure is an ordinary raised
   error the program may `trap`. This is the only control-flow influence
   the outside is permitted.
2. **Read-only injected data.** An effect may provide values injected into
   the application — immutable, ordinary values (the `AST` and `Runtime`
   effects are the canonical cases). Injection never mutates program state;
   an injection op's only failure mode is rule 1's trappable error.

Everything else is outbound only. A provider can observe what the program
sends it; it cannot reach back in.

**The trap law (owner, 2026-08-13).** Not trapping a possible effect error
compiles perfectly fine — and becomes a **runtime exception**. There is no
"catch-all" at the root of the app. When an application breaks, the
call-stack is known and reported correctly. (Correct reporting is
[plan_call_stack.md](../plan_call_stack.md)'s deliverable — REF: STACK.)

**[PROPOSED — trap does not discharge the row.]** Trapping an effect's error
governs control flow; it does not un-touch the outside. A fn that raises and
traps internally still carries the row.

**[PROPOSED — generated fns carry computed rows.]** Desugar-generated fns
(`ck_start`, `ck_send_*`, mailbox plumbing) get their rows by the same
inference as written code, never by authorship. No generated fn is exempt.

## Open (owner)

- Higher-order effect polymorphism — a callee's row generic over its
  callback's effects — is unsolved and deferred to the effect-graph stage.

## Migration — the debt the checker collects on landing

Measured 2026-08-13 (scan of 2,218 fns, stdlib + corpus): **268
under-declared fn/effect pairs** — 224 `Assert` (corpus test fns), 39
`Panic` (the floor itself: 25 raise sites, zero `effect Panic` rows in the
stdlib), 3 `Log`, 2 `TaskStore`. Landing E0413 means authoring these rows in
the same slice — never weakening the check to fit the debt.

There is a **deliberate planted defect** in `tests/corpus/greeter/Main.ck`:
a `spawn` that over-declares `effect Log`, left there specifically to trip
the over-declaration check when it lands. Do not clean it up.

Gates, when the checker lands: E0413/E05xx cells for every row position,
three-layer enforcement, and the 268-pair debt count as a shrink-only
ratchet from day one.

## IST (2026-08-13)

Rows **denote** (E0506, slice 3a: every row entry must name a declared
effect) but are **not yet checked** against incurrence — the cell
`effect_row_is_not_checked_yet` is the BROKEN marker. `Assert` is declared
in `Assert.ck`; `Log`/`Panic` are the other real effects. Stateless provider
DI works end to end; the actor provider form (`actor X provides E`) landed at
slice 3c-i, 2026-08-13 — [effects.md](effects.md)'s IST section is the record,
not this line.
