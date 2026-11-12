---
kind: information
subjects: [traits-and-guards]
named-by: user
born: 2026-11-12
session: a5966d0e-bdf1-4948-b147-06e6c7e3b126
---
# A type gets a trait only through impl; composes is not a way to give a type a trait

A type has a trait because an `impl` block says so, with its bodies:

```
impl Add<i32, i32, i32> { fn add(a: i32, b: i32) -> i32 = Floor::iadd<i32>(a, b) }
```

`newtype List<T, size: Size> composes Collection<T, size>, Equals, Ord, Show, Concat` was the second spelling of the same fact. It goes: `List` gets one `impl` per trait, its bodies calling the compiler's floor where the compiler delivers the behaviour, as the integers do. A data type such as `IntegerBound` gets a trait like `Error` the same way.

A trait that requires another trait, written `trait Ord composes Equals` in the old stdlib, is a different idea: a rule between traits, not a fact about one type. It stays parked until a program needs it, and then it gets its own spelling.

## Why
One spelling for one fact: every trait a type has is written where its body is.

## Edges
- refines -> trait-impl-calls
