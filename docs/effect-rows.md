# Effect rows — local, exact, and inferred up the graph

**Status:** locked 2026-05-27.

**One line:** a function's written `effect` row names *exactly* the effects its own body incurs **directly**; effects of the functions it calls are **inferred** by the effect graph and never restated. Transitive effects are computed, not threaded.

## The rule

A function's `effect` clause must equal the set of effects it incurs **directly** — an effect is incurred directly when the body names one of its operations (`Log::info`, `Net::send`, …). Two-sided, one invariant (`row == direct effects`):

| Direction | Condition | Diagnostic |
|---|---|---|
| **Under-declare** | body calls an operation whose effect is *not* in the row | `E0413` (already specified — [effects.md · Enforcement](effects.md)) |
| **Over-declare** | row names an effect the body uses *no* operation of | **new effects-block code** (`E05xx`, number assigned when the effect-graph slice registers it) |

Effects reaching the body through a **called function** are not written and not required: the graph propagates them. `fn greet(...) effect Log { Log::info(...) }` declares `Log` because it calls `Log::info` directly. A caller `fn run() { greet(...) }` writes **no** row for `Log` — it calls a function, not an operation; the graph knows `run` transitively needs `Log`.

`E0413` and the new over-declaration code are the two halves of one check: the written row is pinned to mean precisely "the side effects this body performs," never "what my callees perform."

## Why — the function-coloring argument

A language feature that changes the entire surface of a codebase is a smell. C#'s `async`/`await` and Haskell's `IO` are *contagious*: an async caller must be async, its caller too, ad redundum — the "color" rides the type surface of every intermediate function. The contagion is not the effect; it is the **absence of a boundary that discharges it**. Nothing below `main` satisfies `IO`, so it stains everything up to `main`.

CkLang has that boundary: the **actor**. Effects are resolved/provided at the actor (callee-driven, per environment — see [effects.md](effects.md), [actors.md · Effects are resolved callee-driven](actors.md)). They do not need to ride the type surface of every intermediate function to reach a provider, so there is no color to propagate. Inside the bounded, scoped actor the substrate is ambient; at the actor boundary the graph wires it. Compilers are fast and cheap; wiring the substrate is their job. Code should describe **data and behavior**, not restate the substrate ad infinitum.

The over-declaration code is what *enforces* this locality: because a written row may name only direct effects, the contagious annotation is unwritable — the compiler rejects `effect Log` on a function that merely calls a logger. The rule that catches the over-declaration is the same rule that keeps coloring out.

## How it composes with locked decisions

- **`Alloc<Ctx>` is implicit** and **`Meta` is ambient (never in a row)** — [effects.md](effects.md). Both are substrate inferred and surfaced only where introduced. This doc generalizes that into the principle: **rows are local indicators of direct effect; the graph owns transitivity.**
- **An actor's effect set is *computed*** from its slots' rows plus everything they transitively call ([actors.md](actors.md) already states "the actor needs `Log` — without restating it"). The entry actor's computed set is the whole app's effect surface — but it is **inferred**, and it is meaningful: the app's complete **capability manifest**, which is exactly what the DI layer wires to providers. Inferred and useful, never hand-written boilerplate.
- **Effect-name uniqueness** (`E0501`, name-resolution slice N2) is a *separate* concern — there is one `effect Log` in the project. This doc is about *rows*, not *names*; they do not interact.

## Stage and scope

Effect-row checking lives in the **effect-graph stage** (planned `impl/06-effect-graph.md`, not yet scaffolded; blocked on todos #3 Async and #7 standard-effect contracts — see [impl/slices.md](impl/slices.md)). It runs *after* name resolution (N3/N4 must resolve `greet` and `Log::info` first) and computes, per function, the inferred row = direct ops ∪ ⋃(callee rows) as a fixpoint over the call graph's SCCs — cheap, consistent with the multi-pass-validation commitment ([impl/README.md](impl/README.md)). This doc locks the *meaning* that stage will implement; no checker code exists yet.

## Open edge — higher-order functions

When an effect enters through a **function-valued argument** (`fn each(xs, f)` with `f` effectful), it is not lexically local to the callee — it depends on the caller's choice of `f`. Pure local inference cannot see it, so the model needs **effect polymorphism**: the callee's row is generic over its callback's effects. This is the one place "local + inferred" is not free. Deferred to the effect-graph stage; flagged here so it is not forgotten, not solved here.

## Deliberately-left defect — do **not** "fix" it

`tests/corpus/greeter/Main.ck` declares:

```
spawn() -> Unit effect Log {
  greet("world")     // calls greet; performs NO direct Log operation
}
```

`spawn` incurs no *direct* `Log` effect — it calls `greet`, which does. Under this rule that `effect Log` is **over-declaration**, and it already **contradicts [actors.md](actors.md)'s** "without restating it" rule. It is left in place **on purpose** as a real compiler-level-testing fixture: when the effect-graph over-declaration check lands, this corpus app must trip it (a genuine planted defect, per the corpus's "examples must be real" charter — see [compiler-level-testing.md](compiler-level-testing.md)). **Do not clean it up** until the check exists to catch it; cleaning it up early destroys the test.

## Reconciliation

[effects.md · Enforcement](effects.md) states only the under-declaration direction (`E0413`) today; it should add the over-declaration direction and the exact-row statement, and link here. [actors.md](actors.md)'s "computed … without restating it" language is already correct, as is its `Counter` example (`spawn … effect Log, Time` with direct `Log::info` / `Time::now` calls — direct effects). These edits are left to the docs-reconciliation pass to avoid colliding with in-flight work.
