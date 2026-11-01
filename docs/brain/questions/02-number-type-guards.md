# May a guard name plain number types, as in `where T is i32 or i64`?

## The situation

Today we decided: a guard names traits only. These are now refused, and the help shows the written form:

```
fn kind<T>(o: T) where T is Option -> Int      // refused: write fn kind<U>(o: Option<U>)
fn count<T>(xs: T) where T is List -> Int      // refused: write fn count<U, n: Size>(xs: List<U, n>)
```

This one is still allowed:

```
fn twice<T>(x: T) where T is i32 or i64 -> T = x + x
```

It names two number types, not a trait.

## The two answers

**A. Refuse it too.** A guard says what a function needs, and that is a trait. Adding is the trait `Add`:

```
fn twice<T>(x: T) where T is Add<T, T, T> -> T = x + x
```

Every type that can add, works. The cost: a function that really means "any integer" waits until the stdlib has an
`Integer` trait.

**B. Keep it.** A list of number types stays a valid guard.

## My recommendation: A

It is the same reason as for `Option` and `List`: the guard should say what the function uses, not list the types it
happens to accept today.

## Your answer

A or B:
