# Handoff: the rewrite of ckc, 2026-10-14

Range: `791a374d..HEAD`, 23 commits. 522 cktests, all green in `scripts/test.sh`; cka is red and ignored.
Work continues on branch `rewrite`.

## What was done

- `a1c67fa2` the checker runs over the HIR alone, as steps the driver runs, writing write-once slots.
  NodeTables, BoundNames and Agreement are deleted.
- `e6f9c0d3`, `942789b4` the HIR builder alone desugars.
- `b334c1ab` the seal.
- `cca77958` trait and impl method signatures are written once, by one Signature step.
- `eaa701fa` and `6e3c014b..26f100fa` an impl's type parameters have one identity; a `# refusals` section holds
  `check` to exactly its refusals.
- `2a0d37f7` the call graph pins no own type parameter of a reached method: the dead half of `d8f7f0d2` is reverted.
- `e50be434` a refused impl method is left out at the types its trait declares it takes, held by the same rule as
  an answer. A refusal in `roster.Add` abandons `impl.Trait` alone, so the impl's method bodies are still checked,
  and a refused impl leaves each method of its trait, so its calls stop silently.
- `8a9e3c49` one `TypeResolver.Applied` rule holds the type arguments of a data type and of an impl's trait to count
  and kind. Count is E0708, kind is the new E0778.

## The owner's rulings

- Replace outright, never beside: "I much rather everything breaks and we fix it one problem at a time than
  skipping things and having duplicate code."
- Every refusal is reported, in source order.
- Every refusal gets an error code.
- The stdlib cannot see project names. Not built yet.
- Passes write into write-once slots on HIR nodes, with no side tables.
- cka is ignored for now. A worker never loosens a gate.

## Queue

In this order.

1. The refusals matcher drops placeless `ckc: msg` failures: `CkLang.CLI/TestRun.cs:150-177`, `Failures.cs:36`.
   Then migrate the 284 `# trap` tests to `# refusals` and delete Trap.
2. Abandoned as its own slot state, plus must-write `Builds`, `Variant`, `Narrower` and `HirImpl.Arguments`.
3. The `HirIf` operator shape and `OperatorResolver.OverTruth`.
4. Check the stdlib's Floor bodies once. Today `Floor::iadd<i16>` in an i8 add passes.
   The Floor leaf type-argument count at `OperatorResolver.cs:131` is a third arity rule outside `Applied`.
5. A trait head, so a trait's `T` has one identity, and `TypeOwners` derived from the slot.
6. The stdlib blind to project names.
7. Constants bound in module scope.

## Parked

- Programs calling methods with their own generics.

## Known gaps

- On 2026-10-14 a worker checked the unrelated stash `slice7-wip` out over the tree by mistake and reverted it.
  The stash is intact. Check for stray empty directories or lost ignored files under `docs/brain/graph` and `src/`.
- Leftovers from earlier sessions remain: the `worktree-agent-*` worktrees, `worktree-console-stdlib`,
  `merge-stage`, `wip_v2`, and the stash `slice7-wip`.
