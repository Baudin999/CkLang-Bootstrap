---
kind: information
subjects: [mutation-and-lists, proofs-and-safety]
named-by: user
born: 2026-10-09
session: e8581384-c805-489c-9cb3-e14fa5d98c22
---
# An append that does not fit writes nothing and returns CollectionFull, which the caller matches

`append` puts the filled items of B into the free slots of A, and A keeps its type. When they do not all fit, it
writes nothing: the list stays as it was and the call returns the error. A partial append never happens.

```
record CollectionFull { free: Int, needed: Int }

mut xs {
   match xs.append(ys) {
   | Unit => ...
   | CollectionFull => ...
   }
}
```

The result is `Unit or CollectionFull`, a functional error in a union, and the caller handles it. A dropped result is
refused like any other dropped value. `CollectionFull` is a real error through `impl Error<CollectionFull>`. Where the
prover knows the items fit, the type stays the union and a MIR pass removes the arm that cannot happen.

## Why
HFT, satellites, robotics and game engines cannot raise, so a full list is an error the program handles. In the user's
words: "This returns an error ... it could return Unit or CollectionFullError (or something like that). this means
that the caller should handle the error." Writing nothing on a partial fit leaves the caller one state to reason about.

## Edges
- part-of -> no-runtime-raise
- part-of -> types-hard-values-soft
- serves -> cklang-domains
- refines -> functional-error-in-union
- refines -> list-model
