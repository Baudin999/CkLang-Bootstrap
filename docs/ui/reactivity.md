# UI reactivity — the actor loop is Svelte 4

**Status:** proposed 2026-07-07 (design captured from session). The *model* below is decided; surface-syntax items marked **provisional** are open and flagged in [Provisional syntax](#provisional-syntax).

**One line:** a UI component is an actor; its reactivity is the actor loop (`message → new state → re-render`), which is exactly Svelte 4's `assignment → recompute` with two principled deviations — the mutation trigger is `with mut` (not `=`), and derived values carry a **checked, manifest label** (`reactive`) rather than an inferred sigil (`$:`) or a per-value rune (`$derived()`).

## Why this is not a new mechanism

Svelte 4 compiles `count += 1` into "mark dirty → recompute the view." A CkLang component already does the same thing: a handler runs, changes state via `with mut`, the scheduler re-projects `render()`. **The reactivity you want is the actor loop you already have** — see [actors.md](../actors.md) and [scheduler](../decisions/decisions-scheduler-model.md). Nothing here adds a runtime reactivity system; it names the parts.

```
Svelte 4                         CkLang actor
────────────                     ─────────────
count += 1        (assignment)   self with mut { count: count + 1 }   (handler)
        ↓ mark dirty                     ↓ scheduler
view recomputes                  render() re-projected → surgical update
```

## The three regions of a component

A component actor reads as three labeled regions. The label *is* the manifest signal — you never infer which is which.

| Region | What it is | How it changes | Svelte 4 analog |
|---|---|---|---|
| `state { … }` | the reactive **roots** — owned fields | **only** `with mut`, only inside a handler | top-level `let` |
| `reactive name() -> T { … }` | pure **functions of state**, memoized | never assigned; recomputed when a dependency changes | `$: name = …` |
| handlers | code that changes state / performs effects | run on a message | `function …()` + `on:click` |

```ck
actor Counter {
  state {
    count: u32
  }

  reactive doubled() -> u32 { count * 2 }     // pure, zero-arg, reads state

  Increment() {
    self with mut { count: count + 1 }        // the only way `count` moves
  }

  render() -> View<Counter> {
    <button onClick={Increment}>{count} × 2 = {doubled}</button>
  }
}
```

## The mutation trigger is `with mut`, not `=`

Svelte 4's reactivity is *built on assignment*; that trigger cannot survive [the mutation model](../decisions/decisions-error-and-type-model.md) (bare `=` is not a mutation path in CkLang — `with` / `with mut` is). This is the whole delta on the write side, and it is cosmetic: the reactive *consequence* is identical. `on:click={increment}` → `onClick={Increment}`; `count += 1` → `self with mut { count: count + 1 }`. Same reactive graph.

## `reactive` — a checked, manifest label

`reactive` is **not** decorative and **not** redundant with inference. It is the same pattern CkLang already uses for types: a manifest declaration the compiler *verifies*. A field's type is "recoverable" from its initializer; you write it anyway, and the compiler checks the two agree. `reactive` is that, for state-derived values.

**The cross-check (two-sided, one invariant — a member marked `reactive` must be a pure function of state):**

| Direction | Condition | Diagnostic |
|---|---|---|
| **Mislabelled** | a `reactive` member has an effect row, takes arguments, or writes state | `E06xx` *(number assigned when the reactivity slice registers it)* |
| **Unlabelled** | a member used as a reactive value is pure + zero-arg + state-reading but not marked | `E06xx` *(same slice)* |

The keyword and the inference check each other. That is strictly stronger than either alone, and it is the [architecture-as-enforced-contract](../principles.md) stance applied to language design: intent is declared **and** machine-verified, never merely inferred-and-invisible.

### Why a keyword, when the compiler could infer it

Because **you cannot `grep` for an absence.** "No effect row + zero args + reads state" is inference the *reader* must run at every site. `grep -n 'reactive '` is one token. Grep-friendly verbosity is intent (principles.md:45 — "`grep` is a complete index"); manifest CkLang exists so the reader never re-derives what could be declared. The label also gives the [meta stream](../meta-substrate.md) a *named* node: a recompute event reads `reactive doubled recomputed`, not an anonymous expression.

### Why this is not the `$derived()` rune

The runes model was deliberately **not** taken. The distinction is the granularity of the annotation:

- A **rune** wraps a *value at the use site* and composes everywhere: `let doubled = $derived(count * 2)`, and it forces `let count = $state(0)` too. Per-value magic that leaks into helper functions.
- A **keyword** is a *declaration-site label* — like `fn` / `data` / `record` / `state` — written **once**, invisible at every use site (`{doubled}`, never `{$derived doubled}`).

`reactive doubled()` is Svelte 4's `$:` given a real word instead of a sigil — the model we kept — not the rune we dropped.

### Naming

`reactive` is chosen deliberately:

- **`derive` is already reserved** — principles.md:250 takes Rust's `derive` for standard-contract derivation (trait-level). It cannot mean two things.
- **`derived`** sits one character from `derive` — a dyslexia-hostile near-homograph and a semantic clash with the reserved word. Rejected for the same reason the codebase avoids the Ident/Indent trap.
- **`reactive`** is visually and semantically distinct from `derive`, reads as an adjective on the member, and matches the Svelte mental model the design is anchored to.

The word is the owner's final call; the model underneath it is what is locked: **a checked, manifest label on state-derived values, declared once, verified by the compiler.**

## No VDOM — surgical updates

Svelte's real innovation is *no virtual DOM*: the compiler knows which view node reads which variable, so a state change pokes exactly the affected node. CkLang has *more* static information than Svelte — typed state, pure `render`, manifest field reads — so the compiler generates the same surgical updates: "`count` changed → update this node." There is no runtime tree-diff. This is Svelte-4 reactivity and the "unambiguous performance, no bloat" promise as a single decision.

## The line: reactive values may be implicit-and-pure; effects must be explicit

This is the one principled deviation from Svelte 4, and it is what makes a CkLang UI replayable:

- **Reactive values** may be implicit and pure — labeled with `reactive`, computed from state, never touching the world.
- **Effects** must be explicit and **message-triggered**, declared in an effect row. Svelte 4's reactive *statement with an effect* (`$: if (count > 10) log(…)`) is **not** ported: it fires a side effect off a state change through a hidden channel, which fights [effect rows](../effect-rows.md) (local, exact, declared) and the [meta stream](../meta-substrate.md) — an implicit effect is invisible and unreplayable. Put it in the handler that caused the change:

```ck
Increment() -> Unit effect Log {
  let next = count + 1
  self with mut { count: next }
  when next > 10 { Log::warn("too big") }   // declared in the row → lands in the meta stream
}
```

The same purity signal that lets `reactive` be memoized is what makes it safe to treat as reactive. One principle, both jobs.

## Two-way binding (provisional)

`bind:value` is kept as sugar that lowers to the legal form — a message that performs `with mut`:

```ck
<input bind:value={name} />
// ≡  <input value={name} onChange={SetName} />
//    where  SetName(v: String) { self with mut { name: v } }
```

## What we deliberately did not take from Svelte

| Svelte feature | Decision | Reason |
|---|---|---|
| assignment-as-reactivity (`count += 1`) | trigger becomes `with mut` | bare `=` is not a mutation path |
| `$:` reactive **declarations** | kept, as `reactive` (labelled + checked) | grep-able, manifest, cross-checked |
| `$:` reactive **statements** (effects) | **dropped** | hidden effects fight effect rows + replay |
| Svelte 5 runes (`$state` / `$derived` / `$effect`) | **dropped** | per-value use-site magic; we label declarations, not values |
| virtual DOM / runtime diff | **never introduced** | compile-time surgical updates instead |

## Provisional syntax

Decided: the model — actor-loop reactivity, `state` / `reactive` / handler regions, `with mut` trigger, the `reactive` cross-check, effects-must-be-explicit, no VDOM. Open (owner's call, do not treat as locked):

- the word `reactive` vs. alternatives;
- reference form in `render`: `{doubled}` (field-like, Svelte-parity) vs. `{doubled()}` (grep-visible call);
- `bind:` sugar and its `onChange` lowering;
- the exact `with mut { … }` record-update surface form;
- event-binding syntax (`onClick={Increment}`) and how a handler names its message — specified with composition, not here.

## See also

- [actors.md](../actors.md) — the actor slot model and the loop this rides on
- [effect-rows.md](../effect-rows.md) — why effects stay explicit and local
- [meta-substrate.md](../meta-substrate.md) — why named reactive nodes matter for replay
- `docs/ui/composition.md` *(next)* — XML composition, `<Component/>` vs `<primitive>`, props, children, hosting
