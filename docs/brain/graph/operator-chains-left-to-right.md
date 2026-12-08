---
kind: information
subjects: [syntax, operators]
named-by: user
born: 2026-12-08
session: 6c53acd8-b21a-42aa-a924-adbe49a42435
---
# Operators of one precedence chain left to right, as written; comparisons and equality do not chain

Precedence orders different operators first, then a chain of one precedence groups left to right:

```
a + b * c          // a + (b * c): * binds tighter
a - b + c          // (a - b) + c
a ++ b ++ c        // (a ++ b) ++ c
a && b && c        // (a && b) && c
List<T, a + b + c> // sizes read the same table
a < b < c          // refused: write a < b && b < c
a == b == c        // refused
```

This holds for arithmetic, `++`, shifts, bitwise operators, `&&` and `||`. `Operators.ck` still declares only an
operator's precedence; the left grouping is the language's one rule, never an operator's own property, and the compiler
never regroups a chain because an operator looks associative.

## Why
The user found writing `(a + b) + c` a burden and wanted chaining. The grouping stays fixed because for bounded integers
`(a + b) + c` can overflow where `a + (b + c)` does not, and the proofs see the difference. A comparison chain stays
refused because in mathematics `a < b < c` means both comparisons, while a left fold would compare a bool with `c`.

## Edges
- refines -> operators-read-first
- refines -> prefix-operators-from-the-table
