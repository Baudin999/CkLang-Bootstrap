# When an append reads its own list, which list does it see?

## The situation

An append adds elements to a list:

```
let mut xs: List<Int, 6> = [1, 2, 3];
mut xs with xs ++ [10, 20];      // xs is now 1, 2, 3, 10, 20
```

That one is clear. The question only comes up when an element *reads `xs` itself*. `xs.pos()` is the first
empty slot: before the append it is 3.

```
let mut xs: List<Int, 6> = [1, 2, 3];
mut xs with xs ++ [10, xs.pos()];
```

## The two answers

**A. The new elements are worked out first, then appended.**
`[10, xs.pos()]` becomes `[10, 3]`, because `xs` has not changed yet. Then both go in.
Result: `1, 2, 3, 10, 3`.

**B. Each element is worked out and written before the next.**
`10` is written into slot 3. Now the first empty slot is 4, so `xs.pos()` gives 4.
Result: `1, 2, 3, 10, 4`.

## Today

The builder built B. Before today the compiler did A.

## My recommendation: A

`[10, xs.pos()]` reads as one value. A value is worked out before it is used, everywhere else in CkLang. With B, what
`[...]` means depends on what it stands next to, and that leaks how the machine writes the slots.

## Your answer

A or B:
