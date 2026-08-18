# 10. Effects and providers

An **effect** is a named set of operations a program can perform, declared apart
from anything that performs them. A **provider** is a module or actor that
services one. The two are wired together at compile time, by an instance
manifest, and nothing about that wiring is dynamic.

This is how the language talks to the outside world without any of it being
built in.

---

## Declaring an effect

```ck
mod Panic

effect Panic {
   /// <summary>Raise a payload with an AI-readable hint; never returns.</summary>
   fn raise<T>(payload: T, hint: String) -> Nothing
   fn raise<T, C>(payload: T, hint: String, cause: C) -> Nothing

   test {
      fn raise<T>(payload: T, hint: String) -> Nothing {}
      fn raise<T, C>(payload: T, hint: String, cause: C) -> Nothing {}
   }
}
```

```ck
mod Assert

effect Assert {
   fn check(cond: Bool, hint: String) -> Unit
   fn is_true(cond: Bool, hint: String) -> Unit
   fn equal<T>(a: T, b: T, hint: String) -> Unit

   test {
      fn check(cond: Bool, hint: String) -> Unit {}
      fn is_true(cond: Bool, hint: String) -> Unit {}
      fn equal<T>(a: T, b: T, hint: String) -> Unit {}
   }
}
```

An effect body holds operation signatures **and** a `test { … }` block — the
effect's own in-memory mock ([chapter 12](12-testing.md)). The block is
mandatory, and an effect declared without one is refused *(DELIVERED — cell
`effect_declaration_without_a_test_block`)*:

```
error[E0510]: effect `Store` declares no `test { … }` block. An effect body is
operation signatures PLUS its bundled mock, and the mock is what every consumer
resolving to `Store` gets under test — write `test { … }` mirroring the
operations one for one, same signatures; the bodies may be empty
```

It is not a convenience. An effect's mock is the mock **every** consumer that
resolves to that effect gets under test, so an effect without one is an
interface nothing can be tested against — the mocks-as-parameters model has no
mock to pass. The rule holds for a marker effect with no operations too: one
law, no carve-out for the degenerate arity.

Today the compiler checks the block's **presence** only. A mock's operations
mirror the effect's — same names, same signatures, with bodies free to be empty
— but that shape is not yet machine-checked *(DESIGNED)*, so an empty
`test {}` satisfies E0510.

Operations are called by qualified name:

```ck
Verdict::observe(passed, text, hint, site_file, site_start, site_end);
Panic::raise(Refusal::Inexact, "…");
```

---

## Effect rows

An effect is not something a function may quietly perform. **A function's header
names exactly the effects its body incurs directly**, and the compiler checks it:

```ck
fn quotient(a: Int, b: Int) -> Int effect Panic { … }

test fn a_true_predicate_should_pass() -> Unit effect Assert { … }
```

Omit the row and the call is refused *(DELIVERED — fixture
`docs/examples/effect_row`)*:

```
error[E0413]: `quotient` incurs effect `Panic` but does not name it in an
`effect` row. A row names exactly the effects a body incurs directly, so an
operation of `Panic` called here must be declared — write `effect Panic` on
`quotient`
```

Read the phrase the diagnostic uses: **exactly** the effects, **directly**
incurred. Both halves are Law 4.

- **Exactly** — over-cover is as wrong as under-cover. Naming an effect the body
  does not incur is a false claim about the function, and is refused in the same
  way as omitting one. A row is not a permission grant you widen to be safe.
- **Directly** — the row describes *this* body, not its callees' bodies. A
  function that calls `quotient` does not thereby name `Panic`; `quotient`'s row
  is `quotient`'s.

A row takes a comma-separated list, up to 8:

```ck
fn emit(…) -> Unit effect Meta, Panic { … }
```

`receive` slots carry rows too — the grammar puts the clause in the same place
([chapter 14](14-grammar.md#actors)).

### Why rows exist at all

An effect row is the same kind of object as `rec<N>` and `while<N>`: a **declared
bound on what a function can do**, checked against what it actually does. `rec<N>`
bounds the frames, `while<N>` bounds the iterations, and the effect row bounds
the *reach* — which effects can be triggered from here, and therefore which
providers a call site can pull into the program.

That makes the reachability question in the two-root split below a decidable
walk rather than an audit, and it is why `unspecified` effects can be confined to
`init` by a check instead of a convention.

---

## Providing an effect

```ck
mod Counter

actor Counter provides Tally {
  let mut hits: Int = 0;

  fn spawn() -> Unit {}

  fn value() -> Int { 42 }
}
```

*(DELIVERED — cell `an_actor_provides_an_effect`, `runs: 42`.)* The whole
program:

```ck
mod Tally

effect Tally {
  fn value() -> Int

  test {
    fn value() -> Int {}
  }
}
```

```ck
mod Main

fn main() -> Int = Tally::value()
```

`fn main` names the *effect*, never the provider. Which module services it is a
compile-time fact, resolved once.

A `provides` clause may sit on a `mod` header or on an `actor`. The difference
is state:

> **A provider module cannot hold state** *(cell
> `a_provider_module_cannot_hold_state`)*. If the operation needs state to
> answer, the provider must be an actor and it must have a declared instance.

---

## The instance manifest

A stateful provider needs a place for its state to live, and the language will
not invent one. `Program.ck` says how many instances of each actor a program may
run:

```ck
mod Program

const instances: List<Tuple<TypeRef, Int>> = [
  (| AssertActor::AssertActor, 1 |)
];
```

The forwarder the compiler generates resolves the instance from **three
compile-time facts**: the placed root supervisor's cell, the instance's placed
field, and its position in the roster. Nothing is looked up.

### The roster arithmetic refuses, it does not warn

*(All DELIVERED, each with a cell.)*

| situation | outcome |
|---|---|
| a stateful provider with **no** declared instance | `E0505` — nothing to service the sink |
| a stateful provider with **two** instances | `E0504` — an unbroken tie |
| an effect with **no** provider at all | `E0503`, and `check` and `run` agree on it |
| an instance count of zero | `E0606` |
| an app redeclaring a stdlib effect | `E0501` |
| a transient (unregistered) stateful provider | cannot service |

Read the two middle rows together. Zero instances is an error because there is
nothing to answer. Two instances is an error because there is *nothing that
decides which one answers* — and a language that picked "the first" would be
picking by file enumeration order, which varies by filesystem. So the arithmetic
does the deciding, and it decides by refusing.

---

## Where this leads: the two-root split — DESIGNED

The instance manifest is one half of a larger idea, and the other half is what
`init` exists for ([chapter 2](02-programs.md), [chapter 16](16-calculator.md)).

A **prep** program — everything reachable from `init` — may name effects declared
`unspecified`:

```ck
effect Dir   unspecified
effect Arena unspecified
```

An unspecified effect answers `List<T, ?>`: a plex with **no compile-time
bound**. That type is the enforcement point, and it is why the rule is a
reachability check rather than a convention:

```
reachable from `init`  ──  may name unspecified effects
reachable from `main`  ──  may not
reachable from both    ──  may not, and therefore serves both
```

The four rules a prep program lives under:

1. **It may name unspecified effects** — the only unbounded things in the tree.
2. **It emits a measurement, never behavior.** It answers one record and the
   build writes it down; prep cannot write a file at all, so nothing it produces
   can be linked into anything that flies.
3. **Nothing it says is believed.** The bounded phase re-checks every number,
   both directions. That is what makes rule 1 safe: prep is a hint generator,
   the bounded phase is the proof.
4. **It carries no claim.** No STEP count, no size claim — it is not the thing
   that flies. In exchange it may never state a *result*, only a measurement.

Status: the bootstrap implements neither `init` roots nor `unspecified` effects.
Probes `01`, `02` and `14` in `CkLang:tests/gaps/` carry the pieces it waits on.

---

## Effects that are not dispatched

Two effects in the standard library carry **no provider at all**, and the reason
is instructive.

`Panic::raise` is compiler-lowered — the error-return transform over the raise
cell — not dispatched. There is nothing to provide.

`Assert::check` / `is_true` / `equal` are compiler-lowered too, because the
assert tier evaluates the predicate and then materializes the predicate's own
**source text**, which no CkLang surface can produce. What the tier does *with*
the evaluated observation is an ordinary call, and that is a separate effect —
`Verdict` — with an ordinary actor provider.

So the split is drawn where a capability genuinely stops: the part that cannot
be written in the language stays in the compiler, and everything downstream of
it is an ordinary provider dispatch. `Assert.ck` declines to declare a module
`fn` named `check`, because ordinary path narrowing would let it win over the
operation and silently unhook the tier.

That is Law 2 defending itself: one name, one meaning, and a place where two
could collide is a place the standard library leaves empty on purpose.

---

**Next:** [Memory](11-memory.md)
