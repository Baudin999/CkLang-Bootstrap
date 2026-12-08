---
kind: information
subjects: [types-and-generics, memory-layout]
named-by: user
born: 2026-12-08
session: 6c53acd8-b21a-42aa-a924-adbe49a42435
---
# An alias prints its own name and the type it ends at, as Span as Meters

Wherever the compiler shows a type written through an alias, in `ckc memory`, frame labels and refusals, it shows the
alias and the type the alias chain ends at. A newtype is a type of its own, so a chain stops there:

```
newtype Meters = Int
type Span = Meters      // Span as Meters
type Steps = Int        // Steps as i64
type Far = Span         // Far as Meters
Int                     // Int as i64
String                  // String as List<byte, 64>
```

A root that is a union is written in parentheses, so it cannot be read as a union of the alias and a side:

```
type Either = Steps or Mark   // Either as (i64 or Mark)
```

This holds for an alias of every kind of type: integers, lists, records, data, unions and newtypes.

## Why
The user's words: "Alias prints it's own name, but shows the root type." What was written is what is read back, and
the root says what the value is. Asked whether `Int` should stay `Int`, he said: "Int is indeed an alias, so it should
print i64, do not hide complexity!"

## Edges
- refines -> pinned-type-spelling
- refines -> alias-vs-newtype
- refines -> list-alias-takes-name
