# Data and unions

A program's values have shapes: a point has two coordinates, a shape is a circle or a rectangle, a lookup finds a
distance or finds no path. This chapter builds those shapes from three pieces: the `record`, the `data` type and the
ad hoc union `A or B`. Then it shows `match`, which takes a value apart, and the pipe `|>`, which chains functions over
a union.

## Records

A record is a named group of fields, each with its type:

```ck 07-data-and-unions/records/Main.ck#types
// A point on a grid of whole numbers.
record Point { x: Int, y: Int }

// A person: an age and where they live. A field may hold another record.
record Person { age: Int, home: Point }
```

A record literal, `Point { x: 1, y: 2 }`, builds one, and `p.age` reads a field. An update writes the fields it
names where the record lies and leaves the others:

```ck 07-data-and-unions/records/Main.ck#main
// The update writes age and home where p lies and leaves nothing else: p's age is 31 and its home (4, 5).
// 31 + 4 + 5 is 40.
// returns: 40
fn main() -> Int {
    let mut p: Person = Person { age: 30, home: Point { x: 1, y: 2 } };
    mut p with { age: 31, home: Point { x: 4, y: 5 } };
    p.age + p.home.x + p.home.y
}
```

```ck 07-data-and-unions/records/Main.ck#test
// A literal writes every field, and an update the fields it names: here only x, so y keeps its 2.
test fn an_update_keeps_the_fields_it_does_not_name() -> Unit {
    let mut q: Point = Point { x: 1, y: 2 };
    mut q with { x: 9 };
    Assert::that(q.x == 9);
    Assert::that(q.y == 2)
}
```

The update is a write, so the record is a `let mut`.

## Data types

A `data` type is a union of records. Each variant after a `|` is a record of its own, with its fields in braces, or
with none:

```ck 07-data-and-unions/shapes/Main.ck#shape
// A shape is a circle, a rectangle or a dot. Each variant is a record of its own.
data Shape {
  | Circle { r: Int }
  | Rect { w: Int, h: Int }
  | Dot
}
```

A value of `Shape` is one of the three. You build it as you build a record, by its variant's name, bare or through
its type: `Circle { r: 2 }`, `Shape::Rect { w: 3, h: 4 }`, `Shape::Dot`.

## match

`match` takes a value apart. It has one arm per variant, each a pattern, `=>` and what the arm answers:

```ck 07-data-and-unions/shapes/Main.ck#area
// The area, with 3 for pi: a whole-number circle.
fn area(s: Shape) -> Int =
    match s {
    | Circle { r } => 3 * r * r
    | Rect { w, h } => w * h
    | Dot => 0
    }
```

The arm knows which variant it holds. `Circle { r }` binds the field `r` of the circle, and a pattern binds only the
fields it names. `rect: Rect` binds the whole variant as its record:

```ck 07-data-and-unions/shapes/Main.ck#binding
// `rect: Rect` binds the whole variant as its record, so the arm reads its fields by name.
fn width(s: Shape) -> Int =
    match s {
    | Circle { r } => 2 * r
    | rect: Rect => rect.w
    | Dot => 0
    }
```

`is` tests one variant, and in the branch where the test holds the name is that variant:

```ck 07-data-and-unions/shapes/Main.ck#is
// In the then of `s is Circle`, s is a Circle, so `s.r` reads its radius.
fn radius(s: Shape) -> Int = if s is Circle { s.r } else { 0 }
```

```ck 07-data-and-unions/shapes/Main.ck#main
// A circle of radius 2 covers 12, a 3 by 4 rectangle 12, and a dot nothing: 24. The rectangle is 3 wide, and the circle
// has radius 2: 24 + 3 + 2 is 29.
// returns: 29
fn main() -> Int {
    let c: Shape = Circle { r: 2 };
    let r: Shape = Shape::Rect { w: 3, h: 4 };
    let d: Shape = Shape::Dot;
    area(c) + area(r) + area(d) + width(r) + radius(c)
}
```

A name is a variant only where a match arm or an `is` test makes it one. Where it may still be one of two variants,
the compiler refuses to read a field only one of them has:

```ck 07-data-and-unions/two-variants/Main.ck
mod Main

data Shape { | Circle { r: Int } | Square { side: Int } | Dot }

// After `s is not Dot`, s may still be a Circle or a Square, and only a Circle has `r`.
// refuses: E0774: 7, 48
fn radius(s: Shape) -> Int = if s is not Dot { s.r } else { 0 }

fn main() -> Int = radius(Shape::Dot)
```

```output 07-data-and-unions/two-variants check
two-variants/Main.ck:7:48: error[E0774]: `s` may be any of Circle, Square here, so `r` is read through no one variant
```

### Every variant has an arm

A data type is closed: its variants are all there is. So a match names every variant, and the compiler refuses one
that forgets a case:

```ck 07-data-and-unions/missing-arm/Main.ck
mod Main

data Color { | Red | Green | Blue }

// The match names Red alone, so Green and Blue have no arm.
// refuses: E0719: 8, 5
fn shade(c: Color) -> Int =
    match c {
    | Red => 1
    }

fn main() -> Int = shade(Color::Green)
```

```output 07-data-and-unions/missing-arm check
missing-arm/Main.ck:8:5: error[E0719]: this match on `Color` does not cover Green, Blue
```

There is no catch-all. `_` would stand for the variants the other arms leave without naming them, and a variant added
to `Color` later would fall into it unseen:

```ck 07-data-and-unions/catch-all/Main.ck
mod Main

data Color { | Red | Green | Blue }

// `_` would stand for Green and Blue without naming them.
// refuses: E0827: 10, 7
fn shade(c: Color) -> Int =
    match c {
    | Red => 1
    | _ => 0
    }

fn main() -> Int = shade(Color::Green)
```

```output 07-data-and-unions/catch-all check
catch-all/Main.ck:10:7: error[E0827]: this match is on `Color`, which is closed: its arms name its variants, and this arm names none but would stand for Green, Blue
```

## Generic data and Option

A data type may take type parameters. A variant written `Just<T>`, with no braces, is the record `Just { value: T }`:
it holds one value of the parameter's type.

```ck 07-data-and-unions/maybe/Main.ck#maybe
// A value that may be missing. `Just<T>` is the record `Just { value: T }`, and `Nothing` holds no field.
data Maybe<T> { | Just<T> | Nothing }
```

`Just(5)` builds it, and the pattern `Just(v)` mirrors the call and binds the one field:

```ck 07-data-and-unions/maybe/Main.ck#or_else
// The value, or the fallback when there is none. `Just(v)` binds the one field, as `Just(5)` builds it.
fn or_else(m: Maybe<Int>, fallback: Int) -> Int =
    match m {
    | Just(v) => v
    | Nothing => fallback
    }
```

The stdlib declares `Option` the same way, and every read of a list's slot answers one, as the next chapter shows:

```ck 07-data-and-unions/maybe/Main.ck#option
// The stdlib's Option is declared the same way, `data Option<T> { | Some<T> | None }`.
fn first_or_zero(o: Option<Int>) -> Int =
    match o {
    | Some(v) => v
    | None => 0
    }
```

```ck 07-data-and-unions/maybe/Main.ck#main
// 5 is there, the second has none and falls back to 7, and Some(30) answers 30: 5 + 7 + 30 is 42.
// returns: 42
fn main() -> Int {
    let here: Maybe<Int> = Just(5);
    let gone: Maybe<Int> = Nothing;
    let some: Option<Int> = Some(30);
    or_else(here, 1) + or_else(gone, 7) + first_or_zero(some)
}
```

## Unions

A data type names its variants once, in its declaration. A union names them where it stands: `Int or NoPath` is a
type whose value is an `Int` or a `NoPath`. Its sides are whole types, any types, and it needs no declaration.

The common use is a functional error: a function answers its result or the error, and its caller must look.

```ck 07-data-and-unions/distance/Main.ck#distance
// The error: no road leads from `from` to `to`.
record NoPath { from: Int, to: Int }

// The distance from one town to another, or NoPath. Each branch answers a value of one side.
fn distance(from: Int, to: Int) -> Int or NoPath =
    if to > 5 { NoPath { from: from, to: to } } else { (to - from) * 10 }
```

An arm of a match over a union names a side by its type. When the subject has no name, `km: Int` binds it:

```ck 07-data-and-unions/distance/Main.ck#hops
// The match has no name for its subject, so `km: Int` binds the Int side. The arm `NoPath` takes the other side.
fn hops(to: Int) -> Int =
    match distance(1, to) {
    | km: Int => km
    | NoPath => 0
    }
```

When it has a name, the type alone is enough, and inside the arm the name is that side. A record side binds its
fields as a variant does:

```ck 07-data-and-unions/distance/Main.ck#named
// The subject has a name, so the arm names the side alone, and inside it `r` is that side: the Int in the first arm,
// the NoPath, whose fields it reads, in the second.
fn describe(r: Int or NoPath) -> Int =
    match r {
    | Int => r
    | NoPath { to } => 0 - to
    }
```

`is` works on a union as it works on a data type:

```ck 07-data-and-unions/distance/Main.ck#is
// `is` tests a side as an arm does, and narrows the name in each branch.
fn reached(r: Int or NoPath) -> Bool = if r is Int { r > 0 } else { false }
```

```ck 07-data-and-unions/distance/Main.ck#main
// distance(1, 4) is 30 and distance(1, 9) is NoPath to 9: hops(4) is 30, describe(far) is -9, and hops(9) is 0.
// 30 - 9 + 0 is 21, and the near one is reached.
// returns: 21
fn main() -> Int {
    let near: Int or NoPath = distance(1, 4);
    let far: Int or NoPath = distance(1, 9);
    if reached(near) && !reached(far) { hops(4) + describe(far) + hops(9) } else { 0 }
}
```

### Errors are values

A function with nothing to answer but its error answers `Unit or` the error. A block that ends without a value
answers `Unit`. The stdlib's trait `Error` asks an error for one thing, its hint, the text a person reads; an `impl`
gives it, as [Traits and generics](09-traits-and-generics.md) explains.

```ck 07-data-and-unions/save/Main.ck#save
// The disk has no room for the bytes to save.
record DiskFull { needed: Int }

// Saving answers nothing when it works, so its other side is Unit. A block with no value answers Unit.
fn save(bytes: Int) -> Unit or DiskFull =
    if bytes > 100 { DiskFull { needed: bytes } } else { }
```

```ck 07-data-and-unions/save/Main.ck#error
// DiskFull is an error through the stdlib's trait `Error`, whose one method is the hint a person reads.
impl Error<DiskFull> {
    fn hint(e: DiskFull) -> String = "the disk has no room left"
}
```

```ck 07-data-and-unions/save/Main.ck#keep
// The caller matches every side: it cannot forget the error.
fn keep(bytes: Int) effect Console -> Int =
    match save(bytes) {
    | Unit => 1
    | full: DiskFull => {
        Console::line(full.hint());
        0
    }
    }
```

```ck 07-data-and-unions/save/Main.ck#main
// 40 bytes fit and 140 do not: the second prints its hint. 1 + 0 is 1.
// prints: the disk has no room left
// returns: 1
fn main() -> Int = keep(40) + keep(140)
```

```output 07-data-and-unions/save run
the disk has no room left
```

`keep` prints, so its row names `Console`. `main` calls no `Console` operation itself, so its row names none.

An error that is part of what a function answers belongs in its answer. The caller cannot ignore it: a match over a
union names every side, as a match over a data type names every variant, and has no `_`:

```ck 07-data-and-unions/closed-union/Main.ck
mod Main

record NoPath { from: Int, to: Int }

// The first match forgets NoPath. The second covers it with `_`, which names no side.
// refuses: E0719: 9, 5
// refuses: E0793: 16, 7
fn forgot(r: Int or NoPath) -> Int =
    match r {
    | n: Int => n
    }

fn hid(r: Int or NoPath) -> Int =
    match r {
    | n: Int => n
    | _ => 0
    }

fn main() -> Int = 0
```

```output 07-data-and-unions/closed-union check
closed-union/Main.ck:9:5: error[E0719]: this match on `Int as i64 or NoPath` does not cover NoPath { .. }
closed-union/Main.ck:16:7: error[E0793]: this match is on `Int as i64 or NoPath`, which is closed: its arms name its sides by type, and this arm names none
```

`Int as i64` is how a diagnostic writes `Int`: the name, and the type it stands for.

### A union is a set of sides

A union is the set of its sides. `Closed or NoPath or Int` is the same type as `Int or NoPath or Closed`. A union of
fewer sides goes into one that holds each of them through `::<T>`, the conversion that loses nothing:

```ck 07-data-and-unions/grow/Main.ck#survey
// A town's gate may be closed.
record Closed { gate: Int }

// The distance from town 1, or NoPath past town 5.
fn distance(to: Int) -> Int or NoPath =
    if to > 5 { NoPath { from: 1, to: to } } else { to * 10 }

// A survey answers what distance answers, or Closed. `::<T>` puts the two-sided union into the three-sided one, which
// holds each of its sides, so it loses nothing.
fn survey(to: Int) -> Int or NoPath or Closed =
    if to > 20 { Closed { gate: to } } else { distance(to)::<Int or NoPath or Closed> }
```

```ck 07-data-and-unions/grow/Main.ck#order
// A union is the set of its sides: `Closed or NoPath or Int` is the same type.
fn score(r: Closed or NoPath or Int) -> Int =
    match r {
    | km: Int => km
    | NoPath => 1
    | Closed => 2
    }
```

The conversion is written, never silent:

```ck 07-data-and-unions/grow-unwritten/Main.ck
mod Main

record NoPath { from: Int, to: Int }

// The larger union holds every side of the smaller one, but the move into it is written, never silent.
// refuses: E0702: 7, 54
fn grow(r: Int or NoPath) -> Int or NoPath or Bool = r

fn main() -> Int = 0
```

```output 07-data-and-unions/grow-unwritten check
grow-unwritten/Main.ck:7:54: error[E0702]: this is `Int as i64 or NoPath`, whose every side `Int as i64 or NoPath or Bool` holds, and a union goes into a larger one only where a coercion is written
```

A union names each type once. An alias is the type it names, so `Int or Steps`, where `Steps` is `Int`, names `Int`
twice:

```ck 07-data-and-unions/side-twice/Main.ck
mod Main

// Steps is another name for Int, so the union names Int twice.
type Steps = Int

// refuses: E0804: 7, 30
fn aliased(n: Int) -> Int or Steps = n

fn main() -> Int = 0
```

```output 07-data-and-unions/side-twice check
side-twice/Main.ck:7:30: error[E0804]: the union `Int or Steps` names `Steps as i64` twice, and a union is the set of its sides
```

With one type on two sides, a match could no longer tell them apart.

## mut match

A `mut match` over a slot of a list binds the filled slot where it lies, so a write to the binding writes the list.
Its `None` arm runs when the slot is empty and may fill it. [Lists and strings](08-lists-and-strings.md) covers lists;
here a list of three people holds two:

```ck 07-data-and-unions/mut-match/Main.ck#main
// The first `mut match` binds the filled slot 1 where it lies: p is that Person, and the write lands in the list. Slot 2
// is empty, so the second takes its `None` arm, which fills it. The ages are 10, 21 and 7: 38.
// returns: 38
fn main() -> Int {
    let mut people: List<Person, 3> = [Person { age: 10, height: 140 }, Person { age: 20, height: 170 }];
    mut match people[1] {
    | Some(p) => { p.age = 21; }
    | None => { }
    }
    mut match people[2] {
    | Some(p) => { p.age = 0; }
    | None => { people[2] = Person { age: 7, height: 120 }; }
    }
    let mut total: Int = 0;
    for p in people {
        mut total with total + p.age;
    }
    total
}
```

Inside the arms, `p.age = 21;` and `people[2] = ...;` are assignments: the `mut match` lets its arms write.

## The pipe

A chain of calls over a union has to match after each step. The pipe `|>` does that matching for you. It sends the
value on the left into the step on its right, and a step takes the sides of the union its parameter names. Every
other side skips the step.

```ck 07-data-and-unions/pipe/Main.ck#steps
record NoPath { from: Int, to: Int }
record Trip { km: Int, legs: Int }

fn distance(to: Int) -> Int or NoPath =
    if to > 5 { NoPath { from: 1, to: to } } else { to * 10 }

fn double(km: Int) -> Int = km * 2

fn fare(t: Trip) -> Int = t.km + 5 * t.legs

fn scale(k: Int, km: Int) -> Int = k * km
```

```ck 07-data-and-unions/pipe/Main.ck#route
// double takes an Int, so the Int side goes in. A NoPath skips the step and is the chain's answer: the chain is
// `Int or NoPath`.
fn route(to: Int) -> Int or NoPath = distance(to) |> double
```

The chain's type is one union: the last step's result and every side that skipped. A caller matches it as any other
union, or returns it as it is.

A step is a function of one parameter, by its name, or a lambda whose parameter writes its type. The type picks the
side. `|>` binds looser than `=>`, so a lambda's body ends at the next `|>` and a lambda step needs no parentheses:

```ck 07-data-and-unions/pipe/Main.ck#plan
// A lambda is a step too: its parameter's type picks the side. Here it turns the distance into the Trip that fare
// takes. A lambda's body ends at the next `|>`, so it needs no parentheses.
fn plan(to: Int) -> Int or NoPath =
    distance(to)
    |> (km: Int) => Trip { km: km, legs: 2 }
    |> fare
```

A step takes one value, the one coming down, so a function of more parameters becomes a step through a lambda. The
pipe has no partial application:

```ck 07-data-and-unions/pipe/Main.ck#scaled
// A step takes one value. A function of two parameters becomes a step through a lambda.
fn tripled(to: Int) -> Int or NoPath = distance(to) |> (km: Int) => scale(3, km)
```

A value that is no union is one side, and goes in as the call's argument:

```ck 07-data-and-unions/pipe/Main.ck#value
// A value that is no union is one side: `4 |> double` is `double(4)`.
fn eight() -> Int = 4 |> double
```

```ck 07-data-and-unions/pipe/Main.ck#main
// route(3) is 60 and route(7) the NoPath to 7. plan(2) is the Trip of 20 km and 2 legs, whose fare is 30.
// tripled(1) is 30. 60 + 7 + 30 + 8 + 30 is 135.
// returns: 135
fn main() -> Int {
    let near: Int = match route(3) {
    | km: Int => km
    | NoPath => 0
    };
    let far: Int = match route(7) {
    | Int => 0
    | p: NoPath => p.to
    };
    let cost: Int = match plan(2) {
    | n: Int => n
    | NoPath => 0
    };
    let thrice: Int = match tripled(1) {
    | n: Int => n
    | NoPath => 0
    };
    near + far + cost + eight() + thrice
}
```

### Sides merge, and a skipped side leaves at once

When two steps can answer the same type, the chain's union names it once:

```ck 07-data-and-unions/pipe-recover/Main.ck#steps
record Seat { row: Int }
record Pass { gate: Int, row: Int }
record Full { seats: Int }

// A flight past 100 is sold out.
fn reserve(flight: Int) -> Seat or Full =
    if flight > 100 { Full { seats: flight } } else { Seat { row: flight } }

// A row past 50 cannot board.
fn board(s: Seat) -> Pass or Full =
    if s.row > 50 { Full { seats: s.row } } else { Pass { gate: 7, row: s.row } }
```

```ck 07-data-and-unions/pipe-recover/Main.ck#fly
// Both steps can answer Full, and the chain's type names it once: `Pass or Full`.
fn fly(flight: Int) -> Pass or Full = reserve(flight) |> board
```

A step whose parameter names several sides takes all of them, so recovering from an error is one more step. A side
that skips a step leaves the chain at once: no later step sees it.

```ck 07-data-and-unions/pipe-recover/Main.ck#rescue
// rescue names both sides of what board answers, so it takes both: recovering from the error is one more step.
fn rescue(p: Pass or Full) -> Int =
    match p {
    | pass: Pass => pass.gate * 100 + pass.row
    | full: Full => 1000 + full.seats
    }

// The Full that reserve answers leaves the chain at once: it never reaches rescue, which sees only the Full that board
// answers. The chain is `Int or Full`.
fn trip(flight: Int) -> Int or Full = reserve(flight) |> board |> rescue
```

```ck 07-data-and-unions/pipe-recover/Main.ck#main
// trip(12) is gate 7, row 12: 712. trip(60): board answers Full, which rescue turns into 1060. trip(200): reserve
// answers Full { seats: 200 }, which skips both steps. 712 + 1060 + 200 is 1972.
// returns: 1972
fn main() -> Int {
    let flights: List<Int, 3> = [12, 60, 200];
    let mut total: Int = 0;
    for flight in flights {
        let got: Int = match trip(flight) {
        | n: Int => n
        | f: Full => f.seats
        };
        mut total with total + got;
    }
    total
}
```

```ck 07-data-and-unions/pipe-recover/Main.ck#test
test fn a_sold_out_flight_never_boards() -> Unit {
    let sold: Pass or Full = fly(200);
    Assert::that(sold is Full)
}
```

### A pipe as a statement

A pipe stands as a statement, as a call does, when its chain answers `Unit`:

```ck 07-data-and-unions/pipe-statement/Main.ck#steps
fn name_of(id: Int) -> String = if id > 5 { "Grace" } else { "Ada" }

fn shout(line: String) effect Console -> Unit = Console::line(line)
```

```ck 07-data-and-unions/pipe-statement/Main.ck#welcome
// The chain answers Unit, so it stands as a statement, as the call `shout(name_of(id));` does. Only shout calls a
// Console operation, so only shout names Console: welcome names no effect.
fn welcome(id: Int) -> Unit {
    id |> name_of |> shout;
}
```

At the end of a block that answers no value, such as a loop's body, the last pipe needs no `;`, as a call there needs
none:

```ck 07-data-and-unions/pipe-statement/Main.ck#all
// A block that answers no value, such as a loop's body, needs no `;` after its last pipe.
fn welcome_all() -> Unit {
    for id in [1, 6] {
        id |> name_of |> shout
    }
}
```

```ck 07-data-and-unions/pipe-statement/Main.ck#main
// prints: Ada
// prints: Ada
// prints: Grace
// returns: 0
fn main() -> Int {
    welcome(1);
    welcome_all();
    0
}
```

```output 07-data-and-unions/pipe-statement run
Ada
Ada
Grace
```

A chain that could still answer another side is refused as a dropped value is, with the same error as the call gets:

```ck 07-data-and-unions/pipe-dropped/Main.ck
mod Main

record NoPath { to: Int }

fn known(id: Int) -> String = if id > 3 { "Grace" } else { "Ada" }

fn lookup(id: Int) -> String or NoPath = if id > 5 { NoPath { to: id } } else { known(id) }

fn shout(line: String) effect Console -> Unit = Console::line(line)

// refuses: E0863: 15, 5

// The chain could still answer NoPath, so the statement would drop it, as the call `lookup(id);` would.
fn welcome(id: Int) -> Unit {
    lookup(id) |> shout;
}

fn main() -> Int = 0
```

```output 07-data-and-unions/pipe-dropped check
pipe-dropped/Main.ck:15:5: error[E0863]: `lookup(id) |> shout;` answers Unit or NoPath, and a call stands as a statement only where it answers Unit
```

### A function parameter as a step

A parameter of type `Fn(...)` is a step as a named function is. It takes the side its own parameter type names, and it
does not matter whether the caller passed a lambda or a named function. These are the steps the chain uses:

```ck 07-data-and-unions/pipe-fn-step/Main.ck#defs
record NoPath { to: Int }

// A distance past 5 has no path. Any other is the distance itself.
fn distance(to: Int) -> Int or NoPath = if to > 5 { NoPath { to: to } } else { to }

fn double(km: Int) -> Int = km * 2

fn read(d: Int or NoPath) -> Int = match d {
| n: Int => n
| p: NoPath => p.to
}
```

```ck 07-data-and-unions/pipe-fn-step/Main.ck#steps
// A Fn parameter is a step as a named function is: on a value that is no union it is the call f(x).
fn on(x: Int, f: Fn(Int) -> Int) -> Int = x |> f

// On a union, f's parameter names the Int side, so f takes it and a NoPath skips f.
fn through(to: Int, f: Fn(Int) -> Int) -> Int or NoPath = distance(to) |> f
```

```ck 07-data-and-unions/pipe-fn-step/Main.ck#main
// A named function and a lambda go to the same parameter. on(3, double) is 6. through(4, double) is 8, and
// through(4, n => n + 1) is 5. distance(8) is a NoPath, which skips f and reads as its 8. 6 + 8 + 5 + 8 is 27.
// returns: 27
fn main() -> Int {
    let a: Int = on(3, double);
    let b: Int = read(through(4, double));
    let c: Int = read(through(4, n => n + 1));
    let d: Int = read(through(8, double));
    a + b + c + d
}
```

### A step that writes in place

A step whose parameter is `mut` writes what it takes where it lies. The first step lends the chain's source, or the
one side of it the step takes:

```ck 07-data-and-unions/pipe-mut/Main.ck#steps
// bump writes the Counter it takes.
fn bump(mut c: Counter) -> Int {
    mut c.count with c.count + c.step;
    c.count
}

fn find(key: Int) -> Counter or NoPath =
    if key > 5 { NoPath { to: key } } else { Counter { count: key, step: 10 } }
```

```ck 07-data-and-unions/pipe-mut/Main.ck#after
// `slot |> bump` lends the Counter inside slot to bump, which writes it where it lies. When slot holds a NoPath, bump
// is skipped and nothing is written. The chain's answer and the place agree: both read the same count.
fn after(key: Int) -> Int {
    let mut slot: Counter or NoPath = find(key);
    let said: Int or NoPath = slot |> bump;
    let written: Int = match slot {
    | c: Counter => c.count
    | p: NoPath => p.to
    };
    let answered: Int = match said {
    | n: Int => n
    | p: NoPath => p.to
    };
    written + answered
}
```

```ck 07-data-and-unions/pipe-mut/Main.ck#main
// find(3) is a Counter of 3 that steps by 10: slot holds 13 afterwards and bump answered 13, so after(3) is 26. find(7)
// is a NoPath to 7, which slot still holds and which skipped bump, so after(7) is 7 + 7. 26 + 14 is 40.
// returns: 40
fn main() -> Int = after(3) + after(7)
```

The pipe lends only a place the code may write. Each wall below is shown beside the direct call that is refused with the same code:

```ck 07-data-and-unions/pipe-mut-walls/Main.ck#walls
fn keep(c: Counter) -> Counter = c

// A plain let is no place to write. The call beside it is refused the same way.
fn plain() -> Int or NoPath {
    let slot: Counter or NoPath = find(3);
    slot |> bump
}

fn plain_call() -> Int {
    let c: Counter = Counter { count: 1, step: 1 };
    bump(c)
}

// A parameter without mut is no place to write.
fn param(d: Counter or NoPath) -> Int or NoPath = d |> bump

fn param_call(c: Counter) -> Int = bump(c)

// A call's answer lies in no place the code may write.
fn made() -> Int or NoPath = find(3) |> bump

fn made_call() -> Int = bump(Counter { count: 1, step: 1 })

// What reaches a later step is the answer of the step before.
fn later() -> Int or NoPath {
    let mut slot: Counter or NoPath = find(3);
    slot |> keep |> bump
}

fn later_call() -> Int {
    let mut c: Counter = Counter { count: 1, step: 1 };
    bump(keep(c))
}
```

```output 07-data-and-unions/pipe-mut-walls check
pipe-mut-walls/Main.ck:29:5: error[E0788]: `slot` is not declared `mut`, so no write changes it
pipe-mut-walls/Main.ck:34:10: error[E0788]: `c` is not declared `mut`, so no write changes it
pipe-mut-walls/Main.ck:38:51: error[E0787]: `d` is a parameter, so no write changes it; a parameter is read only unless it is `mut`
pipe-mut-walls/Main.ck:40:41: error[E0787]: `c` is a parameter, so no write changes it; a parameter is read only unless it is `mut`
pipe-mut-walls/Main.ck:43:30: error[E0944]: a write changes a place: a name, a field or a list slot
pipe-mut-walls/Main.ck:45:30: error[E0944]: a write changes a place: a name, a field or a list slot
pipe-mut-walls/Main.ck:50:5: error[E0944]: a write changes a place: a name, a field or a list slot
pipe-mut-walls/Main.ck:55:10: error[E0944]: a write changes a place: a name, a field or a list slot
```

### Where the pipe refuses

A step must be exact about what reaches it. Each of these is refused where it is written:

```ck 07-data-and-unions/pipe-walls/Main.ck#walls
fn half(n: i32) -> i32 = n / 2
fn wide(r: Int or NoPath or Closed) -> Int = 0
fn id(t: T) -> T = t
fn scale(k: Int, n: Int) -> Int = k * n

// No i32 comes down, so half would never run.
fn never(to: Int) -> i32 or NoPath = distance(to) |> half

// Closed does not come down, so wide's parameter is wider than what reaches it.
fn wider(to: Int) -> Int = distance(to) |> wide

// id is generic: its parameter names no side to pick.
fn generic() -> Int = 5 |> id

// A step takes one value, the one coming down.
fn two() -> Int = 5 |> scale

// A lambda step writes its parameter's type, which picks the side.
fn untyped() -> Int = 5 |> n => n + 1

// A lambda step reads the scope around it and never writes it.
fn fenced() -> Int {
    let mut total: Int = 0;
    3 |> (n: Int) => { mut total with n; n }
}
```

```output 07-data-and-unions/pipe-walls check
pipe-walls/Main.ck:22:54: error[E0988]: this step takes i32, which is no side of Int as i64 or NoPath coming down, so it would never run
pipe-walls/Main.ck:25:44: error[E0989]: this step takes Int as i64 or NoPath or Closed, and Closed is no side of Int as i64 or NoPath coming down
pipe-walls/Main.ck:28:28: error[E0990]: `id` is generic, so its parameter names no side for the step to take
pipe-walls/Main.ck:31:24: error[E0991]: this step takes 2 parameters, and a step takes one, the value coming down
pipe-walls/Main.ck:34:28: error[E0992]: the lambda step's parameter `n` writes no type, which picks the sides it takes
pipe-walls/Main.ck:39:28: error[E0789]: `total` lies outside this lambda, which reads the scope around it and never writes it
```

A named step is the function's name, never a call. A call there is refused while the program is parsed, before any
other check:

```ck 07-data-and-unions/pipe-call/Main.ck
mod Main

fn scale(k: Int, n: Int) -> Int = k * n

// A named step is the function's name, never a call: the pipe has no partial application.
// refuses: E0993: 7, 32
fn called() -> Int = 5 |> scale(2)

fn main() -> Int = 0
```

```output 07-data-and-unions/pipe-call check
pipe-call/Main.ck:7:32: error[E0993]: a step is a function by its name, never a call: the pipe calls it on the value coming down
```
