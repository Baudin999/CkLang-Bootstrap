---
kind: information
subjects: [mutation-and-lists]
named-by: user
born: 2026-12-07
session: b3a2dfd8-8edb-4e20-bd50-d138c4a8d989
---
# `a ++ b` makes a new list of both sizes; `append` fills a list's free slots and keeps its size

`a ++ b` is Concat: from `List<X, N>` and `List<X, M>` it makes a new `List<X, N + M>`, by the size arithmetic we
already decided, and changes neither list. The sizes of both are clear at the call, and it can never overflow:
`List<X, 2> ++ List<X, 3>` is `List<X, 5>`, as `String<2> ++ String<3>` is `String<5>`.

`append` puts the items of B into the free slots of A. A keeps its type, `List<X, N>`, and the write is in place:
`mut xs with xs.append(ys)`. An append that is not proven to fit is a compile error.

## Why
In the user's words: "++ is Concat", and of the operation that adds the sizes: "It should be clear when calling
`append` what the sizes of a and b are." The two names were his to swap: "if your "concat" is now what I defined as
"append", I do not mind swapping." The stdlib already gives `++` the summed bound, so `++` keeps it, and the in-place
fill is `append`.

## Edges
- refines -> list-model
- relates-to -> append-must-fit
- relates-to -> size-is-type
