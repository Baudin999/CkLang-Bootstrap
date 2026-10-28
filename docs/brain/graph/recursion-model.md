---
kind: information
subjects: []
named-by: user
born: 2026-10-28
session: 6c088734-6d0b-4477-bf93-f49e7feb37a3
---
# A recursive call that can be replaced in place needs no stack bound; recursion that stacks frames is bounded with rec<N>

```
// in place: the call is the last thing, nothing waits for its answer
fn sum_to(n: Int, acc: Int) -> Int =
   if n == 0 { acc } else { sum_to(n - 1, acc + n) }

// stacks frames: each level waits for the one below
fn depth(t: Tree) -> Int =
   match t { | Leaf => 0 | Node(l, r) => 1 + max(depth(l), depth(r)) }
```

`sum_to` compiles to in-place mutation: overwrite `n` and `acc`, then jump back to the start. It uses one frame however deep it goes. It is a loop, so it still answers to the Laws' step bound like any loop. `depth` keeps a frame per level, so it is spelled with `rec<N>` and runs at most N frames deep. Unbounded recursion that stacks frames is refused, because the deepest call chain must be known at compile time. The old reason, one static region per function, no longer holds.

## Why
In the user's words: "If we can substitute the recursive call with a literal value, we're safe, it's just in place mutation." The execution stack is deterministic, so every frame-stacking chain needs a bound, and a call replaced in place adds no frame.

## Edges
- refines -> deterministic-execution-stack
- refines -> rec-unroll-by-factor
