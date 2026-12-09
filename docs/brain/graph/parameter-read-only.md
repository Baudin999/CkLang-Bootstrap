---
kind: idea
subjects: [mutation-and-lists, calls-and-lambdas]
named-by: agent
born: 2026-10-06
---
# A parameter is read-only unless it is declared mut; a mut parameter writes the caller's place in place

`fn append(mut a: List<T, n>, items: List<T, m>)` may write `a`, and the write lands in the place the caller passed,
with no copy in and no copy out. The signature is enough: the call is plain, `append(l, items)` or `l.append(items)`.

A mut place is a subset of its type: every mut Int is an Int, not every Int is a mut Int. So a let mut passes to a
plain parameter, which only reads it, and only a place the caller may write passes to a mut parameter: a let mut, a mut
parameter, a mut for element or a mut match binding. `append(m, items)` on a plain `let m` is refused, because m is not
mutable and append mutates. One call passes a place to a mut parameter at most once and reads it through no other
argument. A parameter without mut stays read-only, and a write through it is refused.

mut sits on the parameter, not in a trait's bound: `fn merge(mut a: A, b: A)` says which of two parameters of one type
is written. It is the parameter form of `mut for` and `mut match`: mut always means this place, written where it lies.
A stdlib function that writes its argument, such as a list's append, declares it mut like any other.

## Why
The user: "drop the mut at the call, the signature is enough" and "we set it on the parameter, and mut Int is a subset
of all Ints". The declaration already says what may change, and the compiler refuses a place that may not; a second
mark at the call repeats it. The mut parameter exists so the actor's ring can live in the stdlib as a generic Ring
written in place, without copying the whole ring out of the actor and back in on every operation.

## Edges
- refines -> mut-for-element-in-place
- relates-to -> mut-match-binds-a-place
- relates-to -> ring-lives-in-the-stdlib
