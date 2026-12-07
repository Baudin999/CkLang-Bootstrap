---
kind: information
subjects: [recursion, calls-and-lambdas]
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

// a cycle: each function in it carries its own bound
fn rec<10> even(n: Int) -> Bool = if n == 0 { true } else { odd(n - 1) }
fn rec<10> odd(n: Int) -> Bool  = if n == 0 { false } else { even(n - 1) }

// a cycle through a lambda: only the holder carries the bound
fn apply(f: Fn(Int) -> Int, n: Int) -> Int = f(n)
fn rec<4> outer(n: Int) -> Int = if n == 0 { 0 } else { apply(m => outer(m), n - 1) }
```

A self-call is in place when its answer is the function's answer and nothing waits on it: it is the function's result, or the result of a branch of an `if` or an arm of a `match` in that position, or the final expression of a block in that position. `sum_to` compiles to in-place mutation: every argument is computed, the parameters are overwritten, and it jumps back to the start. It uses one frame however deep it goes. Every other self-call, as in `depth`, keeps a frame per level.

Both are recursion and both carry `rec<N>`, one spelling and one rule. N counts the levels of recursion, whatever their kind: an in-place round is a level and so is a stacked frame, so a function mixing both is bounded by the one N. Passing N raises the exceeded bound, like a `while<N>` loop past its bound. The stack a program needs is known at compile time, with N frames for a function that stacks them. Recursion without `rec<N>` is refused, and so is `rec<N>` on a function that does not recurse. The old reason for refusing every cycle, one static region per function, no longer holds.

A function on a call cycle through other functions recurses too, so each function in the cycle carries its own `rec<N>`, and a member without one is refused, naming the cycle. N bounds how many of that function's frames are live at once in one chain. Every call around the cycle stacks a frame; only a self-call is replaced in place. The stack a cycle needs is its deepest chain in which every member's live frames stay within that member's own N, plus the chain into and out of it: in `f`, `a` and `b` each under `rec<4>`, where f calls a on some levels and b on others, a and b together hold at most f's 4 frames, not 4 each. A cycle is decided over instances, a function at its concrete types: a chain of distinct instances that ends is plain calls, and a finite cycle among instances runs under the function's one rec<N>. Along a chain a function may be reached again only at types within those it already runs at higher up that chain; a call that grows them is refused, so the instances stay finite.

A cycle through a lambda is the recursion of the function that holds the lambda. In `outer` the chain is outer -> apply<lambda> -> lambda -> outer, and only outer carries `rec<N>`: apply declares nothing, and the lambda has nowhere to write a bound. Each of outer's levels stacks one frame of every function on the path to its next call, so the stack is N times that path, and a `rec<M>` function on the path multiplies it: N times M, not a sum. The level counts travel down the call chain as hidden arguments, from caller to callee, through every function between a counted frame and the lambda's call, so the lambda always counts the chain it runs in; counts captured when the lambda is built would miss a member's frame between them. A recursion that passes a new lambda wrapping its Fn at each level, `wrap(x => f(x) + 1, n - 1)` under `rec<N>`, takes at most N instances, one per level that can run: one count runs across them, a call to another instance stacks a frame, and the call that would enter a level past N is the exceeded-bound raise, so no instance is built for it.

## Why
In the user's words: "If we can substitute the recursive call with a literal value, we're safe, it's just in place mutation." The execution stack is deterministic, so every frame-stacking chain needs a bound, and a call replaced in place adds no frame. An in-place recursion is still a loop, and every loop is bounded, as `while<N>` is; the user decided that `rec<N>` "is for both cases". A declared bound on a function that does not recurse would be a claim the code does not make, which Law 4, exactness both directions, refuses. A function in a cycle is recursive, so the rule that every recursive function is spelled `rec<N>` reaches it with no new spelling; a single bound for the whole cycle would need a spelling outside the functions. A function a lambda passes through does not recurse on its own, and the lambda is the holder's own code, so the recursion is the holder's and its bound stays known at compile time. Refusing a Fn wrapped at each level would make rec<N> lie about what it bounds, and an instance for a level that can never run would be code the program never runs.

## Edges
- refines -> deterministic-execution-stack
- refines -> rec-unroll-by-factor
