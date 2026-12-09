---
kind: information
subjects: [types-and-generics, traits-and-guards]
named-by: user
born: 2026-12-09
session: 6c53acd8-b21a-42aa-a924-adbe49a42435
---
# A newtype inherits only the traits its declaration derives, answering in its own name, and derive(*) inherits every impl

The newtype's declaration says which of its representation's impls it inherits:

```
newtype Meters = Int                          // inherits nothing
newtype Meters = Int derive(Add, Sub, Ord)    // exactly those traits
newtype Text = List<Char> derive(*)           // every impl: a wrapper
```

An inherited impl answers in the newtype's name, not the representation's: `a + a` on Meters is Meters, and `a + 3`
stays refused, because a newtype is never its representation. `a * a` is refused unless Mul is derived.

A trait in the list must be one the representation has, own or inherited. A newtype over a newtype derives only what
its representation has after its own derives. A newtype's own impl of a trait it also derives is an error, so each
trait has one source. `derive` is a reserved word and `derive(*)` one token, so `*` keeps its one meaning as
multiplication; a `*` anywhere else in a derive list is refused. derive belongs only on a newtype with a
representation, never on a machine leaf or a storage newtype. Coercion, literal doors and layout are not impls and
don't change.

## Why
Inheriting every impl let Meters * Meters give Meters unless someone wrote an impl of their own. That is over-cover,
which Law 4 forbids: the declaration now says what the newtype means.

## Edges
- refines -> alias-vs-newtype
- refines -> impl-only
- refines -> widening-keeps-the-value
- refines -> domain-type-newtype-trait
