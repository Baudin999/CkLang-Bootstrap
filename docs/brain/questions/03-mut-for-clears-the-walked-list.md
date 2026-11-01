# May a `mut for` clear a slot of the list it walks?

## The situation

A loop over a list may not change its shape. Appending to the list a loop walks is refused:

```
let mut xs: List<Int, 6> = [1, 2, 3];
mut for x in xs {
  mut xs with xs ++ [x];          // refused: no append while iterating
}
```

But clearing a slot of that same list is allowed today:

```
mut for (x, i) in xs {
  if x > 1 { mut xs with xs.clear(i); }   // allowed today
}
```

A `for` skips empty slots, so clearing the slot the loop stands on changes nothing ahead of it. Clearing a slot ahead
of the loop makes the loop skip it.

## The two answers

**A. Refuse it.** Clearing is a removal. The node `list-shape-fixed-while-used` says a loop may not append, remove or
split the list it walks, only write its slots.

**B. Allow it.** It is a useful way to filter a list in place, and the bits make it safe: nothing moves.

## My recommendation: A

It is what the node already says, and it keeps one simple rule: while you walk a list, its holes stay where they are.
Filtering in place can be a comprehension.

## Your answer

A or B:
