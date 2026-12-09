---
kind: information
subjects: [types-and-generics, mutation-and-lists, syntax]
named-by: user
born: 2026-12-08
session: 6c53acd8-b21a-42aa-a924-adbe49a42435
---
# A signature names a type with one value parameter changed as C<size: n>, and "hello".cut<3>() keeps a list's first slots

A trait such as `Collection` holds over any number of types, so a trait method cannot write out the type it answers.
It names the receiver's type with one value parameter changed: `C<size: n>` is `C` with its value parameter `size` set
to `n`. The size is part of the type, not a field of the value: no list stores its size at run time. Where the type is
known, as in an impl, it is written out.

`cut` is the named, lossy step that keeps a list's first slots; `::<T>` stays lossless.

```
trait Cut<C> where C is Collection {
    // The first n slots, each where it was; the slots from n on are what it loses.
    fn cut<n: Size>(c: C) -> C<size: n>
}

impl Cut<List<E, size: m>> {
    fn cut<n: Size>(c: List<E, size: m>) -> List<E, size: n> { ... }
}

let s = "hello".cut<3>();      // "hel", a String<size: 3>
let xs: List<Int, size: 8> = [1, 2, 3];
let ys = xs.cut<2>();          // [1, 2], a List<Int, size: 2>
```

A generic function with a body names its result the same way; `where` stands before the result type:

```
fn shorten<n: Size>(c: C) where C is Collection -> C<size: n> { c.cut<n>() }
```

The same form reads a value parameter where a name is fresh and sets it where the value is known. A value parameter
need not be a size: Money carries its currency, a value of the data type `Currency`, and its places in its type. An
exact product adds places, so a conversion's result says so:

```
data Currency { | USD | EUR }

record Money<currency: Currency, places: Size> { amount: Decimal<places: places> }

fn convert(m: Money<currency: USD, places: p>, rate: Decimal<places: r>) -> Money<currency: EUR, places: p + r> {
    Money { amount: m.amount * rate }
}

let price: Money<currency: USD, places: 2> = Money { amount: 19.99 };
let euros = convert(price, 0.9231);          // Money<currency: EUR, places: 6>: 18.452769, nothing lost
```

A field declared in a trait is a value parameter of every type that implements it, and reads the same way:

```
trait Foo {
    bar: Int
}

fn getBar(f: Foo<bar: b>) -> Int { b }
```

## Why
In the user's words: "Collection is a trait which can impl over unknow number of types. So we need to generalize over
some of the common elements of that trait's information, in our case, the size." The index is "just indexing for memory
allocation", not a higher-kinded type: the type stays the same and only its size moves. Angle brackets keep the type a
type: `with` changes a value ("We cannot 'with' a type"), and braces after a result type read as a body. The method form
reads as what it does: "hello".cut<3>() "reads well". Currency is one type over its variants, "a sum type over USD and EUR", so `currency` is a value parameter of type `Currency`.

## Edges
- refines -> lossy-is-named
- refines -> size-is-type
- refines -> size-arithmetic-semiring
