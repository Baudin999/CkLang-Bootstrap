---
kind: idea
subjects: [types-and-generics]
named-by: user
born: 2026-10-07
session: ab384fea-fc48-4840-b74b-d4abc9c5bf24
---
# We keep coercion ::<T> lossless and always written; a lossy conversion is a named function saying how information is lost

A value changes type only where the code says so. `::<T>` is coercion: it is legal only when every value of the source type has an exact value in the target type, so nothing is lost. It is a conversion, never inference: the compiler does not widen a value on its own. A literal is no conversion: it takes its slot's type, so `let x: i64 = 3` needs no `::<T>`.

```
let a: i32 = 7
let b = a::<i64>              // every i32 is an i64
let c = a::<f64>              // every i32 is exactly an f64
let s: String<5> = "hello"
let t = s::<String<32>>       // every String<5> fits a String<32>
let n = 3::<NSize>            // into a newtype
let m = n::<Int>              // and back out
```

Anything that can lose information is not a coercion. It is a named function, and its name says how the information is lost:

```
let big: i64 = ...
let x = big::<f64>            // refused: not every i64 is an f64; a named conversion says how it rounds
let f: f64 = 2.7
let i = f.truncate()          // 2
let j = f.round()             // 3
let short = t.slice(0, 5)     // String<32> into String<5>
```

Losing information is wider than rounding numbers. Dropping a field of a record, or putting a string into a smaller string, loses information too, and is spelled as a named step, never as `::<T>`.

## Why
Law 4: nothing truncates, nothing is lossy. A coercion that can lose nothing is safe to write in two characters; a step that loses something must say what it loses, so a reader sees it.

## Edges
- part-of -> formal-proofs
