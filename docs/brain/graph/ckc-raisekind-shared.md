---
kind: information
subjects: [proofs-and-safety, compiler-pipeline]
named-by: agent
born: 2026-10-16
---
# We keep RaiseKind in foundation, the vocabulary every layer shares

RaiseKind is the compiler's name for each run-time error a program can raise. It is an enum in `foundation/` with seven members: `IntegerOverflow`, `DivideByZero`, `ShiftPastWidth`, `ReadOutsideBounds`, `WriteOutsideBounds`, `IterationBoundExceeded` for a `while<N>` past N rounds, and `RecursionBoundExceeded` for a `rec<N>` past N levels.

Every stage that deals with such an error names it by the same member. Take a sum that may overflow:

```
fn add(a: i8, b: i8) -> i8 = a + b
```

MIR carries a fit claim on `a + b` that names `RaiseKind.IntegerOverflow`. The proofs read that kind to choose the warning, E0795 for an overflow. The x86 emitter prints a jump on the overflow flag to the crt's label for `IntegerOverflow`, and the crashed program exits with that kind's code, 101. A divisor that may be 0 goes the same way under `DivideByZero`, which gives E0796.

## Why
MIR, the proofs, LIR and the emitter all name the same run-time errors, and a layer names only the layers before it, so the one shared name belongs below them all.

## Edges
