---
kind: information
subjects: [types-and-generics, syntax]
named-by: user
born: 2026-12-08
session: 6c53acd8-b21a-42aa-a924-adbe49a42435
---
# A field declared in a trait is a value parameter of every type that implements it, read and set as <part: value>

A trait is behaviour, and behaviour sometimes needs data: a field in a trait is the data its methods need, and every
type that implements the trait carries it. It stands in the `< … >` because it is part of the type, and a trait is a type
in a way: `f is Collection`.

A value parameter is part of a type, fixed when compiling: a list's size `n` in `List<T, n>` is one, and so is a field
declared in a trait. A trait has no run-time values, so a field in a trait needs no keyword to tell it from a record
field: it belongs to the type. A field in a record is part of the value and varies at run time.

An impl is over every value of its type: `impl Foo<Bar> {}` says that a `Bar` carries `random`, and gives it no value.
Each `Bar` gets its own when it is built, so `Bar<random: 12>` and `Bar<random: 13>` are two types, both `Bar`s with the
property, as `String<size: 12>` and `String<size: 13>` are. An impl that sets a trait field is refused. A trait may give
a field a default, `random: Int = 12`, and a construction that leaves the field out takes it: `Bar {}` is a
`Bar<random: 12>`. A construction that leaves out a field with no default is refused, as a `String` is never built
without its size. Since defaults are sane, a construction never has to name every value parameter.

Every value parameter is written `part: value` inside the type's angle brackets. A fresh name binds it, a read; a known
value sets it, a write. Where a type is set and it has exactly one value parameter, the value may stand alone:
`Bar<12> {}` and `let s: String<16>`. Where a type reads or binds, the part is always named. A value parameter is otherwise never written by position: `Decimal<places: p>`, not `Decimal<p>`. Type
parameters stay positional and come first, value parameters follow by name: `Foo<T, U, foo: f, bar: b>`. A name bound
where it first appears needs no declaration in the function's or the impl's `<…>`; `<n: Size>` stays for a value
parameter nothing pins, as in `cut`.

The place decides what the form does, as it does for a record, where `Moved { accounts: after }` reads in a match arm
and builds in an expression. A parameter's type is a pattern: it reads, or, where the value is known, it constrains. A
result or a `let` type is a construction: it sets. Since no name is ever shadowed, a name is either fresh and binds, or
known and constrains:

```
fn greet(name: String<size: n>)     // n is new: any size, read into n
fn greet(name: String<size: 16>)    // a known value: only a String<16> is accepted
fn blank() -> String<size: 16>      // in a result: sets the size
```

A trait's field, read:

```
trait Foo {
    bar: Int
}

record Bar {}
impl Foo<Bar> {}

let b = Bar<12> {}                              // a Bar with bar 12; one value parameter, so the shorthand
let c = Bar<bar: 13> {}                         // the same, named
let d = Bar {}                                  // refused: bar has no default

fn getBar(f: Foo<bar: b>) -> Int { b }          // 12 for b, 13 for c, known when compiling
```

A default:

```
trait Foo {
    random: Int = 12
}

record Bar {}
impl Foo<Bar> {}

let b: Bar = Bar {}                             // random is 12
let c = Bar<random: 3> {}                       // random is 3
```

Two traits may name the same field. Where the trait is the parameter's type, the trait says which one is meant. On a
concrete type that implements both, a shared name is written through its trait, as a variant is called through its type;
a name only one trait has needs no prefix, and a bare shared name is refused. A type's own value parameter keeps the
bare name over a trait field of the same name:

```
trait Foo { x: Int }
trait Bar { x: Bool }

record FooBar {}
impl Foo<FooBar> {}
impl Bar<FooBar> {}

let fb = FooBar<Foo::x: 3, Bar::x: true> {}            // two value parameters: each named

fn a(f: Foo<x: n>) -> Int { n }                         // Foo's x
fn c(f: FooBar<Foo::x: n, Bar::x: t>) -> Int { ... }    // both, each through its trait
fn d(f: FooBar<x: n>) -> Int { n }                      // refused: x is Foo's and Bar's
```

A trait with two fields, both read, one set in the answer:

```
trait Sensor {
    rate: Int
    channels: Int
}

fn samplesPerSecond(s: Sensor<rate: r, channels: c>) -> Int { r * c }
fn mono(s: Sensor<rate: r, channels: c>) -> Sensor<rate: r, channels: 1> { ... }
```

A list's size, read and used in the answer:

```
fn pairUp(xs: List<T, size: n>) -> List<(T, T), size: n> { ... }
fn concat(a: String<size: n>, b: String<size: m>) -> String<size: n + m> { a ++ b }
```

A name binds only where it stands alone, `size: n`; a fresh name inside an operation, `size: n + 1`, is refused, since a
pattern reads a value and solves no equation. The same holds for types: in a pattern, a name that is not a known
type binds a fresh type parameter, and a known name is the known type. A typo binds too, which the user accepts: "It's
a generic definition and random words should be accepted", so `impl Cut<List<Strng, size: m>>` is generic in `Strng`.
A function or an impl declares nothing its parameter types or its head bind: `impl<E>`, `fn f<T>(x: T)` and
`fn slots<T, n: Size>(c: List<T, size: n>)` are refused, and so is passing such a value at a call. A function's `<…>`
holds only what no parameter pins, which the caller passes, as `cut<n: Size>`. A type parameter
is never named: `List<T: Int, size: 3>` is refused. The compiler prints a type in the named form, as it is written
where it reads.

An impl head is a pattern too: `places: p` binds `p` for the whole impl, with no `impl<p: Size>` before it:

```
impl Ord<Decimal<places: p>> {
    fn lt(a: Decimal<places: p>, b: Decimal<places: p>) -> Bool = ...
}
impl Something<Foo<T, U, foo: f, bar: b>> { ... }
```

A size, set:

```
fn cut<n: Size>(c: C) -> C<size: n>                       // n is known: it sets size
fn blank() -> String<size: 16> { [] }
```

A type with two value parameters, each named, so a change says which one moves:

```
record Buffer<head: Size, tail: Size> { front: List<byte, size: head>, back: List<byte, size: tail> }

fn grow(b: Buffer<head: h, tail: t>) -> Buffer<head: h + 8, tail: t> { ... }
```

A value parameter of a data type, a currency, and places, read and set at once:

```
data Currency { | USD | EUR }
record Money<currency: Currency, places: Size> { amount: Decimal<places: places> }

fn convert(m: Money<currency: USD, places: p>, rate: Decimal<places: r>) -> Money<currency: EUR, places: p + r>
```

## Why
In the user's words: "All fields declared in a trait can be 'gotten' or 'set' as part of the type ... this generalizes
beautifully", and "when it's part of the trait, it's part of the type ... when it's in a record, it's a value." The
information is already in the argument's type; "we just have to extract it". One form for every named part of a type,
read or written, keeps one rule where there would be three, and costs nothing at run time. The direction, part on the left and value on
the right, is the one record patterns already bind in; `n: size` would read as a declaration one capital letter from
`n: Size`. The user weighed both and kept `part: value`. An impl gives no value because "impl is over EVERY bar
possible ... impl makes sure that Bar has the value property random". The core, in the user's words: "I want that
record to carry every[thing] it needs to allow for the methods of the trait. Traits are behavior, but behavior sometimes
needs data, that's the value parameter." Defaults exist because "we do not need to specify EVERY parameter. Because we
can have sane defaults".

## Edges
- refines -> size-is-type
- refines -> size-arithmetic-semiring
- refines -> trait-type-parameters-only
