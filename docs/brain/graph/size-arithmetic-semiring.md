---
kind: information
subjects: [types-and-generics, arithmetic]
named-by: user
born: 2026-12-08
session: 6c53acd8-b21a-42aa-a924-adbe49a42435
---
# Size arithmetic is a commutative semiring: + and * always hold, subtraction only where proven, no division

Sizes are natural numbers, and the arithmetic over them in a type is a commutative semiring. `n + m` and `n * m`
always hold, so `String<f * n>` and `List<T, a + b>` are types. `n - m` stands only where the proofs show `n >= m`, so
subtraction is a proof obligation, not a new algebra. Division is not there.

Two size expressions are equal when they reduce to the same polynomial, which the checker can always decide. The checker
matches a size against a known one, `n + 3` against `8` makes `n` 5, but never solves an equation such as `n * m = 12`.

```
trait Show<T, s: Size> { fn show(x: T) -> String<s> }

impl<n: Size> Show<List<byte, n>, n> {
    fn show(x: List<byte, n>) -> String<n> { ... }
}
```

## Why
In the user's words: "parameter arithmatic is needed. sum, subtract, product, not sure if we want div that would come
with rounding problems." Naturals have no negatives, so a ring or a group does not fit them; a semiring does, and
division would bring the rounding that never-lose-precision rules out. A trait's answer can then carry a size that
depends on its type, as Show needs.

## Edges
- refines -> list-concat-and-append
- serves -> never-lose-precision
