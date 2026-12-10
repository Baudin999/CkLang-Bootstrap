# Values and types

Every value in CkLang has a type, and every type has a size the compiler knows. This chapter covers the types a
program is built from: the integers, `Bool`, `Char`, the floats and `Decimal`, how a name holds a value, how a type
gets a second name or a new identity, how a value moves from one type to another, and what the operators do.

## The primitive types

The compiler knows no type by name. The stdlib declares them: `Floor.ckh` declares the machine types, and `Types.ck`
gives some of them familiar names.

| Type | What it holds | Bytes |
|---|---|---|
| `i8`, `i16`, `i32`, `i64` | a signed integer | 1, 2, 4, 8 |
| `u8`, `u16`, `u32`, `u64` | an unsigned integer | 1, 2, 4, 8 |
| `byte` | an unsigned 8-bit integer, the unit of a string | 1 |
| `Int` | an alias of `i64`, the integer to reach for first | 8 |
| `Size` | an alias of `u16` | 2 |
| `Bool` | `true` or `false` | 1 |
| `Char` | one Unicode scalar value | 4 |
| `f32`, `f64` | an IEEE 754 binary32 or binary64 float | 4, 8 |
| `Decimal<p>` | an exact number with `p` places after its point | 8 |
| `Unit` | nothing: what a function answers that has nothing to answer | 0 |

A record of one field of each shows them side by side:

```ck 05-values-and-types/scalars/Main.ck
mod Main

// One reading of a probe, a field of each primitive type.
record Reading {
    count: Int,
    small: i8,
    port: u16,
    sample: i32,
    mask: u64,
    raw: byte,
    valid: Bool,
    unit: Char,
    ratio: f64,
    price: Decimal<places: 2>
}

const first: Reading = Reading {
    count: 42,
    small: -3,
    port: 8080,
    sample: 100000,
    mask: 255,
    raw: 7,
    valid: true,
    unit: 'm',
    ratio: 0.5,
    price: 19.99
};

// The other machine types, laid out in a record of their own.
record Rest {
    medium: i16,
    tiny: u8,
    wide: u32,
    single: f32,
    capacity: Size,
    nothing: Unit
}

// The count of the first reading is 42.
// returns: 42
fn main() -> Int = first.count
```

`ckc memory` prints the layout the compiler computed for it. Each field sits at an offset aligned to its own size, so
`port` follows `small` at 10 and `unit` waits for 28:

```output 05-values-and-types/scalars memory Reading
Reading   48 bytes, align 8

  @0   count   Int as i64            8
  @8   small   i8                    1
  @9   ·       padding               1
  @10  port    u16                   2
  @12  sample  i32                   4
  @16  mask    u64                   8
  @24  raw     byte                  1
  @25  valid   Bool                  1
  @26  ·       padding               2
  @28  unit    Char                  4
  @32  ratio   f64                   8
  @40  price   Decimal<places: 2>    8
```

The rest of the machine types lie in a second record. `Unit` takes no byte:

```output 05-values-and-types/scalars memory Rest
Rest      16 bytes, align 4

  @0   medium    i16            2
  @2   tiny      u8             1
  @3   ·         padding        1
  @4   wide      u32            4
  @8   single    f32            4
  @12  capacity  Size as u16    2
  @14  nothing   Unit           0
  @14  ·         padding        2
```

An integer literal such as `42` takes the type of the place it goes into: an `i8` field, a `u16` field or an `Int`.
A fractional literal such as `19.99` is a `Decimal` where a `Decimal` is expected and the nearest float where a float
is.

## Names: const, let and let mut

A `const` is a value fixed when the program is compiled, declared in a module beside its functions:

```ck 05-values-and-types/bindings/Main.ck#const
// The number of wheels on a car, fixed when the program is compiled.
const wheels: Int = 4;
```

A `let` names a value inside a function. It is given once and never changes:

```ck 05-values-and-types/bindings/Main.ck#let
// The wheels of a number of cars: `total` is named once and never changes.
fn all_wheels(cars: Int) -> Int {
    let total: Int = cars * wheels;
    total
}
```

A `let mut` may change, and `mut name with value;` writes it:

```ck 05-values-and-types/bindings/Main.ck#mut
// Counts up in two steps: 3 cars, then 2 more.
fn counted() -> Int {
    let mut cars: Int = 3;
    mut cars with cars + 2;
    cars
}
```

A `mut { }` block is an imperative region: inside it a write is spelled `name = value;`, and the writes run top to
bottom, each seeing the ones before it:

```ck 05-values-and-types/bindings/Main.ck#region
// A `mut { }` block writes with `=`, top to bottom: `y = x + y` reads the x the line before wrote.
fn region() -> Int {
    let mut x: Int = 0;
    let mut y: Int = 2;
    mut {
        x = 10;
        y = x + y;
    }
    y
}
```

Every name is exact, as Law 4 asks. A `let mut` that nothing writes claims a change the code never makes, so it is
refused:

```ck 05-values-and-types/never-changed/Main.ck
mod Main

// `speed` is declared mut, but nothing writes it, so the mut is refused.
// refuses: E0784: 6, 9
fn main() -> Int {
    let mut speed: Int = 30;
    speed
}
```

```output 05-values-and-types/never-changed check
never-changed/Main.ck:6:9: error[E0784]: `speed` is marked mut but never changed
```

### A let without a type

A `let` may leave its type out. The value gives it: the name has the type of what it is given.

```ck 05-values-and-types/untyped/Main.ck
mod Main

// `total` and `copy` write no type: each has the type of its value, an Int.
// returns: 12
fn main() -> Int {
    let total = 5 + 4;
    let copy = total;
    copy + 3
}
```

A name that takes its type from a value still has one: `copy + 3` is checked as an Int.

### No shadowing

A name means one thing in its scope, by Law 2. A second `let` of a name already in scope would hide the first, so it
is refused. Pick a new name for the new value:

```ck 05-values-and-types/shadow/Main.ck
mod Main

// A second `let` of the name `price` would hide the first, so it is refused.
// refuses: E0312: 7, 9
fn main() -> Int {
    let price: Int = 10;
    let price: Int = price + 5;
    price
}
```

```output 05-values-and-types/shadow check
shadow/Main.ck:7:9: error[E0312]: `price` would shadow the name it already means, declared at Main.ck:6:9
```

## Aliases and newtypes

`type` gives a type a second name, and `newtype` makes a new type with the same layout as an old one:

```ck 05-values-and-types/alias-newtype/Main.ck#types
// An alias is another name for the same type: an Age is a u8.
type Age = u8

// A newtype is a type of its own, laid out as its representation: a Meters is no Int. It inherits the traits of Int it
// derives, and no other: Int's `+`, its `-` and its order.
newtype Meters = Int derive(Add, Sub, Ord)
```

An alias is the type it names. An `Age` goes where a `u8` goes and takes `u8`'s `+`:

```ck 05-values-and-types/alias-newtype/Main.ck#alias
// An Age goes where a u8 goes, and takes u8's `+`.
fn next_year(age: Age) -> u8 = age + 1
```

A newtype is a type of its own. Its `derive` lists the traits of its representation it inherits, each impl read at the
newtype, so two `Meters` add up through `Int`'s `+` and subtract through its `-`, each answer a `Meters`, and two
`Meters` compare through `Int`'s order:

```ck 05-values-and-types/alias-newtype/Main.ck#newtype
// Two Meters add up through Int's `+`, and the sum is a Meters.
fn there_and_back(way: Meters) -> Meters = way + way

// One Meters less another is a Meters, through Int's `-`.
fn shortfall(need: Meters, have: Meters) -> Meters = need - have

// Two Meters compare through Int's order.
fn longer(a: Meters, b: Meters) -> Meters = if a > b { a } else { b }
```

A trait the newtype does not derive, it does not have. `Int` multiplies, but a `Meters` does not:

```ck 05-values-and-types/newtype-underived/Main.ck
mod Main

newtype Meters = Int derive(Add, Sub, Ord)

// Meters derives no Mul, so `*` of two Meters finds no impl, though Int has one.
// refuses: E0728: 9, 10
fn main() -> Int {
    let way: Meters = 40::<Meters>;
    (way * way)::<Int>
}
```

```output 05-values-and-types/newtype-underived check
newtype-underived/Main.ck:9:10: error[E0728]: `*` goes through `Mul`, and no impl of `Mul` takes Meters and Meters
```

A newtype derives only what its representation has. `Int` has no `Not`, so a `Meters` has none to derive:

```ck 05-values-and-types/newtype-unheld/Main.ck
mod Main

// Int has no Not, so a Meters has none to derive: a newtype derives only what its representation has.
// refuses: E1010: 5, 29
newtype Meters = Int derive(Not)

fn main() -> Int = 0
```

```output 05-values-and-types/newtype-unheld check
newtype-unheld/Main.ck:5:29: error[E1010]: `Meters` derives `Not`, and its representation Int as i64 has no impl of it
```

A newtype says the rest with impls of its own. Two `Meters` multiplied make a `SquareMeters`, not a `Meters`:

```ck 05-values-and-types/alias-newtype/Main.ck#own
newtype SquareMeters = Int

// Meters derives no Mul, so its own impl says what two Meters multiply into: a SquareMeters.
impl Mul<Meters, Meters, SquareMeters> {
    fn mul(a: Meters, b: Meters) -> SquareMeters = (a::<Int> * b::<Int>)::<SquareMeters>
}

fn floor_area(width: Meters, depth: Meters) -> SquareMeters = width * depth
```

Each trait comes from one source. A newtype that declares an impl of a trait does not derive it too:

```ck 05-values-and-types/newtype-beside/Main.ck
mod Main

// Meters derives Int's Mul and declares a Mul of its own too: one source answers each trait.
// refuses: E1011: 5, 34
newtype Meters = Int derive(Add, Mul)

newtype SquareMeters = Int

impl Mul<Meters, Meters, SquareMeters> {
    fn mul(a: Meters, b: Meters) -> SquareMeters = (a::<Int> * b::<Int>)::<SquareMeters>
}

fn main() -> Int = 0
```

```output 05-values-and-types/newtype-beside check
newtype-beside/Main.ck:5:34: error[E1011]: `Meters` derives `Mul` and declares an impl of it too; one source answers each trait
```

A newtype that only wraps its representation under a name of its own writes `derive(*)` and inherits every impl it
has:

```ck 05-values-and-types/alias-newtype/Main.ck#wrapper
// A Line is a String<16> under a name of its own, and keeps every impl of it: its `pos`, where its text ends, is the
// String's.
newtype Line = String<size: 16> derive(*)

fn length(line: Line) -> Int = line.pos()
```

`derive(*)` beside an impl of a trait the representation has is refused just the same: one source answers each trait.

```ck 05-values-and-types/newtype-every-beside/Main.ck
mod Main

// Meters derives every impl of Int, its Mul among them, and declares a Mul of its own too: one source answers each
// trait, so the `derive(*)` is refused.
// refuses: E1011: 6, 22
newtype Meters = Int derive(*)

newtype SquareMeters = Int

impl Mul<Meters, Meters, SquareMeters> {
    fn mul(a: Meters, b: Meters) -> SquareMeters = (a::<Int> * b::<Int>)::<SquareMeters>
}

fn main() -> Int = 0
```

```output 05-values-and-types/newtype-every-beside check
newtype-every-beside/Main.ck:6:22: error[E1011]: `Meters` derives every trait of its representation and declares an impl of `Mul`, which it has; one source answers each trait
```

A newtype over a newtype derives from what its representation has, its own impls and the ones it derives. A `Leg`
over `Meters` derives `Meters`' `Add`, which `Meters` derives from `Int`:

```ck 05-values-and-types/newtype-over-newtype/Main.ck
mod Main

newtype Meters = Int derive(Add, Ord)

// A Leg is a newtype over Meters, and derives Meters' Add, which is Int's, read at Leg.
newtype Leg = Meters derive(Add)

fn walked(out: Leg, back: Leg) -> Leg = out + back

// 20 meters out and 22 back is 42.
// returns: 42
fn main() -> Int {
    let total: Leg = walked(20::<Meters>::<Leg>, 22::<Meters>::<Leg>);
    total::<Meters>::<Int>
}
```

Only a newtype over a representation derives. An alias is the type it names, so it derives nothing:

```ck 05-values-and-types/newtype-alias-derive/Main.ck
mod Main

// An alias is the type it names, so it has no representation of its own to derive from.
// refuses: E1008: 5, 15
type Age = u8 derive(Add)

fn main() -> Int = 0
```

```output 05-values-and-types/newtype-alias-derive check
newtype-alias-derive/Main.ck:5:15: error[E1008]: `Age` is an alias, the type it names, so it derives nothing: only a newtype over a representation derives
```

`::<T>` moves a value into a newtype and out of it again:

```ck 05-values-and-types/alias-newtype/Main.ck#main
// 20 meters there and back is 40, and an Age of 1 is 2 next year: 42.
// returns: 42
fn main() -> Int {
    let walked: Meters = there_and_back(20::<Meters>);
    let age: Age = 1;
    walked::<Int> + next_year(age)::<Int>
}
```

A newtype never mixes with its representation without that `::<T>`. That is the whole point of one: a `Meters` cannot
be added to an `Int` that might be a count of apples.

```ck 05-values-and-types/newtype-mix/Main.ck
mod Main

newtype Meters = Int derive(Add)

// A Meters is no Int, so `+` of a Meters and an Int finds no impl: the Add Meters derives takes two Meters.
// refuses: E0728: 9, 10
fn main() -> Int {
    let way: Meters = 40::<Meters>;
    (way + 2)::<Int>
}
```

```output 05-values-and-types/newtype-mix check
newtype-mix/Main.ck:9:10: error[E0728]: `+` goes through `Add`, and no impl of `Add` takes Meters and Int as i64
```

## Converting with ::<T>

`value::<T>` converts a value into the type `T`. It keeps the value, always: a conversion that could lose any part of
it is refused when the program is built, never truncated at run time.

Widening is a conversion into a type that holds every value of the old one, such as an `i32` into an `i64`. It always
succeeds:

```ck 05-values-and-types/widen/Main.ck#widen
// Every i32 is an i64, so `::<i64>` widens and keeps the value.
fn wide(x: i32) -> i64 = x::<i64>
```

Narrowing goes the other way, such as an `Int` into an `i8`. The compiler accepts it only where its proofs show the
value fits. Here the test before it keeps `x` within -128 to 127:

```ck 05-values-and-types/widen/Main.ck#narrow
// Not every Int is an i8, but the test before the narrowing keeps x from -128 to 127, so the proofs show it fits.
fn small(x: Int) -> i8 {
    if x >= -128 && x <= 127 {
        x::<i8>
    } else {
        0
    }
}
```

`ckc flow` shows the proof:

```output 05-values-and-types/widen flow
main 21:20 wide((-5)::<i32>) + small(100)::<Int> fits -9223372036854775808 to 9223372036854775807  proven: the value lies in -5 to 95
small 12:9 x fits -128 to 127  proven: the value lies in -128 to 127 by the test x >= -128 at 11:8; the test x <= 127 at 11:21
```

Without such a test the narrowing is refused. A function that narrows its parameter passes the claim to its callers,
so the refusal points at the call that passes 300:

```ck 05-values-and-types/narrow-refused/Main.ck
mod Main

// Nothing keeps x inside an i8, so the narrowing is refused at the call that passes it.
// refuses: E0840: 9, 5
fn any(x: Int) -> i8 = x::<i8>

fn main() -> Int {
    let big: Int = 300;
    any(big)::<Int>
}
```

```output 05-values-and-types/narrow-refused check
narrow-refused/Main.ck:9:5: error[E0840]: `x` in `any` never fits `i8` by the values `any(big)` passes: the proofs know it lies at 300, outside -128 to 127
```

A float turns into an integer through a rounding whose name says how, and `::<Int>` refuses it, as [Floats](#floats)
shows below.

## Literals through a door

A newtype may guard what it holds, such as a percentage that must lie from 0 to 100. It names its door, an impl of the
stdlib's `Literal` trait, whose `from` answers the newtype or an error:

```ck 05-values-and-types/door/Main.ck#door
// A share of a whole, from 0 to 100.
newtype Percent = u8

// What the door answers for a number outside 0 to 100.
record NoPercent { n: Int }

// The door: a literal written where a Percent is expected goes through `from` while compiling.
impl Literal<Percent> {
    fn from(n: Int) -> Percent or NoPercent {
        if n < 0 || n > 100 {
            NoPercent { n: n }
        } else {
            n::<u8>::<Percent>
        }
    }
}
```

A literal written where a `Percent` is expected goes through `from` while the program compiles:

```ck 05-values-and-types/door/Main.ck#use
// 40 lies within 0 to 100, so the door answers a Percent.
// returns: 40
fn main() -> Int {
    let share: Percent = 40;
    share::<u8>::<Int>
}
```

When the door answers an error, the literal is refused where it is written, so no `Percent` the door refused ever
exists:

```ck 05-values-and-types/door-refused/Main.ck#main
// 150 is past 100, so the door answers NoPercent while compiling, and the literal is refused.
// refuses: E0932: 21, 26
fn main() -> Int {
    let share: Percent = 150;
    share::<u8>::<Int>
}
```

```output 05-values-and-types/door-refused check --verbose
door-refused/Main.ck:21:26: error[E0932]: `150` is no `Percent`: its door answers `NoPercent` on it

21 |     let share: Percent = 150;
   |                          ^^^

Write a value the door takes. A value known only as the program runs goes through `from` by a call, which answers the error to handle.
```

## Marked literals

A number may carry a marker glued to its digits: `12%` or `5km`. The compiler knows no marker of its own. A newtype
claims one with the stdlib's `Literal` trait, by naming it in `suffix`, and the literal is then a value of that newtype
wherever it stands, so a `let` needs no type for it:

```ck 05-values-and-types/marked/Main.ck
mod Main

// A share of a whole, from 0 to 100.
newtype Percent = u8

// What a claim answers for a number outside 0 to 100.
record NoPercent { n: Int }

// `12%` is a Percent only because this claim owns `%`. Its `from` runs while compiling, on the digits.
impl Literal<Percent, suffix: "%"> {
    fn from(n: Int) -> Percent or NoPercent {
        if n < 0 || n > 100 {
            NoPercent { n: n }
        } else {
            n::<u8>::<Percent>
        }
    }
}

// `12%` makes `share` a Percent, and 100% fits.
// returns: 112
fn main() -> Int {
    let share = 12%;
    let full = 100%;
    share::<u8>::<Int> + full::<u8>::<Int>
}
```

A claim without a marker is the door above. A marker no claim owns is refused:

```ck 05-values-and-types/marked-unowned/Main.ck
mod Main

newtype Percent = u8

// No claim owns `%`, so `12%` is no value.
// refuses: E0998: 8, 17
fn main() -> Int {
    let share = 12%;
    0
}
```

```output 05-values-and-types/marked-unowned check
marked-unowned/Main.ck:8:17: error[E0998]: `12%` is marked `%`, and no claim owns that marker
```

### Money

A marker may also stand in front of its body. A claim names it in `prefix`, as it names a trailing one in `suffix`. The
stdlib's `Currencies.ck` does so for money: `$` is USD and `EUR` is EUR, so `$12.99` is a `Money<currency: USD,
places: 2>` and `EUR23.44` a `Money<currency: EUR, places: 2>`. The body may be a fraction when the claim's `from`
takes a `Decimal`, as Money's does. The body reaches `from` as an exact `Decimal` with the places written, so `$12` has
0 places and `$12.999` has 3:

```ck 05-values-and-types/money/Main.ck
mod Main

// The stdlib's `Currencies.ck` claims `$` and `EUR` as prefixes: the marker stands in front of the body.
// Each annotation spells what the literal is: the currency its marker names and the places its body writes.
test fn a_marker_in_front() -> Unit {
    let price: Money<currency: USD, places: 2> = $12.99;
    let euros: Money<currency: EUR, places: 2> = EUR23.44;
    Assert::that(price.amount == 12.99);
    Assert::that(euros.amount == 23.44)
}

// A body with no fraction has 0 places, and a body keeps every place it writes: `$12.999` has 3. A point with no
// fraction after it, as `12.`, writes a Decimal of 0 places.
test fn the_body_keeps_its_places() -> Unit {
    let whole: Money<currency: USD, places: 0> = $12;
    let fine: Money<currency: USD, places: 3> = $12.999;
    Assert::that(whole.amount == 12.);
    Assert::that(fine.amount == 12.999)
}

// returns: 0
fn main() -> Int = 0
```

Against a claim whose `from` takes an `Int`, a fractional body is refused:

```ck 05-values-and-types/money-fraction-int/Main.ck
mod Main

newtype Percent = u8

record NoPercent { n: Int }

// This claim's `from` takes an Int, so its literals are whole.
impl Literal<Percent, suffix: "%"> {
    fn from(n: Int) -> Percent or NoPercent {
        if n < 0 || n > 100 {
            NoPercent { n: n }
        } else {
            n::<u8>::<Percent>
        }
    }
}

// `12.5%` writes a fraction no Int holds.
// refuses: E1014: 21, 16
fn main() -> Int {
    let half = 12.5%;
    0
}
```

```output 05-values-and-types/money-fraction-int check
money-fraction-int/Main.ck:21:16: error[E1014]: `12.5%` writes a fraction, and the claim of `Percent` takes its body as Int as i64
```

A marker is glued to its body. With a space between them, `$` starts no token. A marker that is a word, as `EUR`,
reads as a name instead, and `EUR 12` is refused as a name followed by a number:

```ck 05-values-and-types/money-spaced/Main.ck
mod Main

// A marker is glued to its body: with a space, `$` starts no token.
// refuses: E0811: 6, 17
fn main() -> Int {
    let price = $ 12;
    0
}
```

```output 05-values-and-types/money-spaced check
money-spaced/Main.ck:6:17: error[E0811]: the character `$` starts no token
```

```ck 05-values-and-types/money-spaced-word/Main.ck
mod Main

// `EUR` is a word, so it reads as a name, and a name followed by a number is no statement.
// refuses: E0156: 6, 21
fn main() -> Int {
    let price = EUR 12;
    0
}
```

```output 05-values-and-types/money-spaced-word check
money-spaced-word/Main.ck:6:21: error[E0156]: expected `;`, found `12`
```

A word can be a marker too. Whether `EUR23` is a literal or a name depends on which claims are in scope, not on how it
is spelled: while a claim owns `EUR`, `EUR23` is Money, and a word no claim owns stays a name:

```ck 05-values-and-types/money-word/Main.ck
mod Main

// Currencies.ck claims the word `EUR`, so `EUR23` is a euro literal. `x12` and `MAX2` are words no claim owns, so
// they stay names.
fn x12() -> Int = 12

// `23.` is a Decimal of 0 places, as in the listing above.
test fn a_claimed_word_is_a_marker() -> Unit {
    let held: Money<currency: EUR, places: 0> = EUR23;
    Assert::that(held.amount == 23.)
}

test fn an_unclaimed_word_stays_a_name() -> Unit {
    let MAX2 = 2;
    Assert::that(x12() + MAX2 == 14)
}

// returns: 0
fn main() -> Int = 0
```

So a name that is a claimed word and digits could never be read, and it is refused where it is declared:

```ck 05-values-and-types/money-word-name/Main.ck
mod Main

// While a claim owns `EUR`, a name `EUR2` could never be read, because `EUR2` is a literal. It is refused where it
// is declared.
// refuses: E1015: 7, 9
fn main() -> Int {
    let EUR2 = 2;
    0
}
```

```output 05-values-and-types/money-word-name check
money-word-name/Main.ck:7:9: error[E1015]: `EUR2` is declared as a name, and `EUR` is a marker a claim owns: `EUR2` reads as a literal
```

The body glued to a marker is written in decimal digits, so `$0x1F` is refused:

```ck 05-values-and-types/money-hex/Main.ck
mod Main

// The body glued to a marker is written in decimal digits, so a body in hex is refused.
// refuses: E1016: 6, 17
fn main() -> Int {
    let price = $0x1F;
    0
}
```

```output 05-values-and-types/money-hex check
money-hex/Main.ck:6:17: error[E1016]: `$0x1F` has the body `0x1F`, and a marked literal's body is written in decimal digits
```

The currency is part of the type, so two currencies are two types and `$12 + EUR5` is refused:

```ck 05-values-and-types/money-currencies/Main.ck
mod Main

// Dollars and euros are two types, and no `+` takes both.
// refuses: E0728: 6, 21
fn main() -> Int {
    let mixed = $12 + EUR5;
    0
}
```

```output 05-values-and-types/money-currencies check
money-currencies/Main.ck:6:21: error[E0728]: `+` goes through `Add`, and no impl of `Add` takes Money<currency: USD, places: 0> and Money<currency: EUR, places: 0>
```

The one way across is `convert`, which takes a `Rate<from: USD, to: EUR, places: r>`. The stdlib knows no rate, so the
program writes its own. `convert` keeps every digit of the product, so its places add, `p + r`:

```ck 05-values-and-types/money-convert/Main.ck
mod Main

// The stdlib knows no rate, so the program writes one: 0.9231 euros for a dollar. `convert` answers the exact
// product, and its places add: 2 and 4 make Money<currency: EUR, places: 6>.
// returns: 1
fn main() -> Int {
    let price = $19.99;
    let rate: Rate<from: USD, to: EUR, places: 4> = Rate { per: 0.9231 };
    let euros: Money<currency: EUR, places: 6> = price.convert(rate);
    if euros.amount == 18.452769 { 1 } else { 0 }
}
```

## Operators

The stdlib declares every operator in `Operators.ck`: its symbol, its precedence and the trait it calls. They bind as
in C, tightest first:

| Precedence | Operators |
|---|---|
| 11 | prefix `-`, `~`, `!` |
| 10 | `*`, `/`, `rem` |
| 9 | `+`, `-` |
| 8 | `++` |
| 7 | `<<`, `>>` |
| 6 | `<`, `<=`, `>`, `>=` |
| 5 | `==`, `!=` |
| 4 | `&` |
| 3 | `^` |
| 2 | `\|` |
| 1 | `&&` |
| 0 | `\|\|` |

A chain of one precedence groups left to right, as written:

```ck 05-values-and-types/arithmetic/Main.ck#precedence
// `*` binds tighter than `+`, as in school.
test fn times_before_plus() -> Unit = Assert::that(2 + 3 * 4 == 14)

// A chain of one precedence groups left to right: (10 - 4) - 3.
test fn left_to_right() -> Unit = Assert::that(10 - 4 - 3 == 3)
```

An integer division drops its fraction toward 0, and `rem`, the remainder, takes the sign of the left side:

```ck 05-values-and-types/arithmetic/Main.ck#division
// An integer division drops the fraction, toward 0.
test fn division_drops_the_fraction() -> Unit = Assert::that(7 / 2 == 3 && -7 / 2 == -3)

// The remainder takes the sign of the left side.
test fn remainder_takes_the_left_sign() -> Unit = Assert::that(7 rem 2 == 1 && -7 rem 2 == -1)
```

The bitwise operators bind looser than `==`, as in C, so they go in parentheses. `>>` of a signed integer keeps its
sign:

```ck 05-values-and-types/arithmetic/Main.ck#bits
// `&`, `|` and `^` bind looser than `==`, as in C, so each sits in parentheses.
test fn bitwise() -> Unit = Assert::that((12 & 10) == 8 && (12 | 10) == 14 && (12 ^ 10) == 6 && ~0 == -1)

// `>>` of a signed integer keeps its sign.
test fn shifts() -> Unit = Assert::that(1 << 4 == 16 && -16 >> 2 == -4)
```

`!`, `&&` and `||` work on `Bool`. `&&` skips its right side when its left side is false, so `halves_to_five(0)`
never divides by 0:

```ck 05-values-and-types/arithmetic/Main.ck#logic
// `!` negates a Bool, and `&&`, `||` and `!=` combine and compare.
test fn logic() -> Unit = Assert::that(!false && (1 < 2 || 2 < 1) && 3 != 4)

// `&&` skips its right side when its left side is false, so a divisor of 0 is never divided by.
fn halves_to_five(d: Int) -> Bool = d != 0 && 10 / d == 5

test fn and_skips_its_right_side() -> Unit = Assert::that(!halves_to_five(0) && halves_to_five(2))
```

`ckc test` runs them:

```output 05-values-and-types/arithmetic test
ok    arithmetic::times_before_plus
ok    arithmetic::left_to_right
ok    arithmetic::division_drops_the_fraction
ok    arithmetic::remainder_takes_the_left_sign
ok    arithmetic::bitwise
ok    arithmetic::shifts
ok    arithmetic::logic
ok    arithmetic::and_skips_its_right_side
tests: 8 passed, 0 failed
```

A comparison answers a `Bool`, so it never chains. Write `a < b && b < c`:

```ck 05-values-and-types/chain/Main.ck
mod Main

// A comparison answers a Bool, never another number, so `a < b < c` is refused.
// refuses: E0146: 5, 52
fn between(a: Int, b: Int, c: Int) -> Bool = a < b < c

fn main() -> Int = 0
```

```output 05-values-and-types/chain check
chain/Main.ck:5:52: error[E0146]: `<` and `<` cannot chain: the result of `<` is never its own left operand
```

`++` joins two lists or two strings, and [Lists and strings](09-lists-and-strings.md) shows it.

### Overflow

An integer has a fixed range, and an answer outside it is never wrapped. Where both sides are known while compiling,
an answer that does not fit is refused:

```ck 05-values-and-types/overflow/Main.ck
mod Main

// Both lets are known, and their product, 2^63, is one past the largest Int, so the compiler refuses it.
// refuses: E0764: 8, 5
fn main() -> Int {
    let big: Int = 4611686018427387904;
    let two: Int = 2;
    big * two
}
```

```output 05-values-and-types/overflow check
overflow/Main.ck:8:5: error[E0764]: the value 9223372036854775808 does not fit `Int as i64`, which holds -9223372036854775808 to 9223372036854775807; a value known at compile time is refused, never truncated
```

The same holds for a literal too large for its slot:

```ck 05-values-and-types/literal-past/Main.ck
mod Main

// An i8 holds -128 to 127, so 300 does not fit it.
// refuses: E0764: 6, 17
fn main() -> Int {
    let b: i8 = 300;
    b::<Int>
}
```

```output 05-values-and-types/literal-past check
literal-past/Main.ck:6:17: error[E0764]: the value 300 does not fit `i8`, which holds -128 to 127; a value known at compile time is refused, never truncated
```

Where the values are known only as the program runs, `ckc check` warns with E0795, and the operation carries a check
that crashes the run if it overflows. [The ckc tool](03-the-ckc-tool.md) shows such a warning and its check.

## Char

A `Char` is one Unicode scalar value, written between single quotes. A char literal takes escapes such as `'\n'`, `'\t'`
and `'\''`. A Char converts into an integer that holds it, and compares by its value:

```ck 05-values-and-types/char/Main.ck#char
// A Char is one Unicode scalar value: a letter, an escape or an emoji.
fn code(c: Char) -> Int = c::<Int>

test fn a_char_is_its_scalar_value() -> Unit = Assert::that(code('a') == 97 && code('\n') == 10 && code('\t') == 9 && code('\'') == 39 && code('€') == 8364)

// Chars compare by their scalar value.
test fn chars_order_by_value() -> Unit = Assert::that('a' < 'b' && 'Z' < 'a')
```

A `Char` is no number, so it has no arithmetic:

```ck 05-values-and-types/char-no-sum/Main.ck
mod Main

// No impl gives Char a `+`, so a sum of Chars is refused.
// refuses: E0728: 5, 30
fn next(c: Char) -> Char = c + 1

fn main() -> Int = 0
```

```output 05-values-and-types/char-no-sum check
char-no-sum/Main.ck:5:30: error[E0728]: `+` goes through `Add`, and no impl of `Add` takes Char and Int as i64
```

## Decimal

`Decimal<p>` is CkLang's exact fractional number: a count of units of 10^-p, laid out as one `i64`, as the
`Reading` above shows. A fractional literal is a `Decimal` with as many places as it writes after its point. `+` and
`-` keep the places, `*` by an `Int` keeps them, and `*` of two decimals adds them, so nothing is rounded:

```ck 05-values-and-types/decimal/Main.ck#decimal
// A price in cents: a Decimal<2> counts hundredths, exactly.
fn total(price: Decimal<places: 2>, count: Int) -> Decimal<2> = price * count

// 0.10 + 0.20 is 0.30 exactly, with no binary rounding, and 1.00 - 0.01 is 0.99.
test fn tenths_add_up() -> Unit = Assert::that(0.10 + 0.20 == 0.30 && 1.00 - 0.01 == 0.99)

// Three items at 19.99 cost 59.97.
test fn three_items() -> Unit = Assert::that(total(19.99, 3) == 59.97)

// A product of two decimals adds their places: 0.15 * 19.99 is the Decimal<4> 2.9985.
test fn a_product_adds_the_places() -> Unit = Assert::that(0.15 * 19.99 == 2.9985)
```

A decimal widens into more places with `::<T>`, and the value stays the same:

```ck 05-values-and-types/decimal/Main.ck#widen
// Widening into more places keeps the value: 1.5 is 1.500.
test fn more_places_keep_the_value() -> Unit = Assert::that(1.5::<Decimal<3>> == 1.500)
```

## Floats

`f64` and `f32` are IEEE 754 floats, with their operators and a square root. A float becomes an `Int` through a
rounding that names how it drops the fraction: `round`, `truncate`, `floor` or `ceil`.

```ck 05-values-and-types/floats/Main.ck#floats
// A float is an IEEE 754 binary64, f64, or binary32, f32. A fractional literal where an f64 is expected is the nearest
// f64.
fn hypotenuse(a: f64, b: f64) -> f64 = (a * a + b * b).sqrt()

test fn three_four_five() -> Unit = Assert::that(hypotenuse(3.0, 4.0) == 5.0)

// A float turns into an Int by a named rounding: round takes a half away from 0, floor goes down.
test fn rounding_is_named() -> Unit {
    let half: f64 = 2.5;
    Assert::that(half.round() == 3 && half.truncate() == 2 && half.ceil() == 3 && half.floor() == 2)
}
```

```output 05-values-and-types/floats test
ok    floats::three_four_five
ok    floats::rounding_is_named
tests: 2 passed, 0 failed
```

`::<Int>` names no rounding, so it refuses a float:

```ck 05-values-and-types/float-to-int/Main.ck
mod Main

// An f64 may hold a fraction, a NaN or an infinity, which no Int holds, so `::<Int>` of one is refused.
// refuses: E0801: 5, 27
fn whole(x: f64) -> Int = x::<Int>

fn main() -> Int = 0
```

```output 05-values-and-types/float-to-int check
float-to-int/Main.ck:5:27: error[E0801]: this is f64, which `::<Int>` does not convert: an integer holds no fraction, no NaN and no infinity
```

[Functions](06-functions.md) comes next: how to write the functions these values flow through.
