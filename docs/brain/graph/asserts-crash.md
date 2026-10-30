---
kind: idea
subjects: [proofs-and-safety]
named-by: user
born: 2026-10-08
session: d0aa84a3-94e9-408e-bb47-d0d2d65b561a
---
# A failed assert logs and crashes the program on purpose; it is never trapped

An assert is how a programmer guards the program and gathers information. When an assert fails, the program logs what it can and crashes. No `trap error` arm can catch it: the programmer said this must hold, and it did not.

```
fn withdraw(balance: Int, amount: Int) effect Assert -> Int {
  Assert::that(amount <= balance)
  balance - amount
}
```

This is the one deliberate crash a program writes itself. Every other error the program can cause is proven impossible, raised and trapped, or returned.

## Why
In the user's words: "a failed assertion is there to log and crash the program! It's how programmers guard and gather info".

## Edges
- refines -> trap-before-code
