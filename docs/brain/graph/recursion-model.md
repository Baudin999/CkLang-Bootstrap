---
kind: information
subjects: []
named-by: user
born: 2026-10-28
session: 6c088734-6d0b-4477-bf93-f49e7feb37a3
---
# Every recursive function carries rec<N>: N bounds its rounds when the call is replaced in place and its frames when it stacks them

```
// in place: the call is the last thing, nothing waits for its answer
fn rec<100> sum_to(n: Int, acc: Int) -> Int =
   if n == 0 { acc } else { sum_to(n - 1, acc + n) }

// stacks frames: each level waits for the one below
fn rec<32> depth(t: Tree) -> Int =
   match t { | Leaf => 0 | Node(l, r) => 1 + max(depth(l), depth(r)) }
```

A self-call is in place when its answer is the function's answer and nothing waits on it: it is the function's result, or the result of a branch of an `if` or an arm of a `match` in that position, or the final expression of a block in that position. `sum_to` compiles to in-place mutation: every argument is computed, the parameters are overwritten, and it jumps back to the start. It uses one frame however deep it goes. Every other self-call, as in `depth`, keeps a frame per level.

Both are recursion and both carry `rec<N>`, one spelling and one rule. N counts the levels of recursion, whatever their kind: an in-place round is a level and so is a stacked frame, so a function mixing both is bounded by the one N. Passing N raises the exceeded bound, like a `while<N>` loop past its bound. The stack a program needs is known at compile time, with N frames for a function that stacks them. Recursion without `rec<N>` is refused, and so is `rec<N>` on a function that does not recurse. The old reason for refusing every cycle, one static region per function, no longer holds.

## Why
In the user's words: "If we can substitute the recursive call with a literal value, we're safe, it's just in place mutation." The execution stack is deterministic, so every frame-stacking chain needs a bound, and a call replaced in place adds no frame. An in-place recursion is still a loop, and every loop is bounded, as `while<N>` is; the user decided that `rec<N>` "is for both cases". A declared bound on a function that does not recurse would be a claim the code does not make, which Law 4, exactness both directions, refuses.

## Edges
- refines -> deterministic-execution-stack
- refines -> rec-unroll-by-factor
