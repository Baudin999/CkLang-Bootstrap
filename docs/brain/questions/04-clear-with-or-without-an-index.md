# How does `clear` take its optional slot?

## The situation

`clear` has two forms:

```
mut xs with xs.clear();      // clears every slot
mut xs with xs.clear(2);     // clears slot 2
```

The stdlib's `Collection` trait declares only the first, `fn clear(c: T) -> T`. The second works because the checker
knows about it, not because anything declares it. CkLang has no optional parameters and no overloads, so there is
no way to write it down today.

## The answers

**A. Two names.** `clear()` clears all, `clear_at(i)` clears one. Both are declared in the trait like any method.

**B. Overloads.** A trait may declare two methods with one name and different parameters.

**C. Keep it as it is.** The checker knows `clear(i)`; nothing declares it.

## My recommendation: A

It needs no new language feature, every method stays declared, and the name says what it does. C is a shortcut: the
compiler knowing something the stdlib cannot write. B is a large feature for one method.

## Your answer

A, B or C:
