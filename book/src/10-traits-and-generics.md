# Traits and generics

A trait names what a type can do. A generic function works at many types, and a guard says which. This chapter shows
both, then how the operators you have used all along are trait calls, and `::<T>`, the conversion that loses nothing.

## Traits and impls

A trait declares methods by their signatures, over a type parameter that stands for the type that has the trait:

```ck 10-traits-and-generics/area/Main.ck#trait
// What a shape can tell: its area. A trait declares its methods by their signatures alone.
trait Area<T> {
    fn area(shape: T) -> Int
}
```

A type has a trait because an `impl` says so, and the impl writes the bodies:

```ck 10-traits-and-generics/area/Main.ck#impls
record Square { side: Int }
record Strip { length: Int, width: Int }

// A type has a trait because an impl says so, with the bodies.
impl Area<Square> {
    fn area(shape: Square) -> Int = shape.side * shape.side
}

impl Area<Strip> {
    fn area(shape: Strip) -> Int = shape.length * shape.width
}
```

A trait method is called on a value, `sq.area()`, through the trait at its type, `Area<Square>::area(sq)`, or through
the trait alone, `Area::area(st)`, which finds the impl from the argument. All three reach the same impl:

```ck 10-traits-and-generics/area/Main.ck#main
// The three spellings reach the one impl: on the value, through the trait at its type, and through the trait alone.
// 9 + 9 + 20 is 38.
// returns: 38
fn main() -> Int {
    let sq: Square = Square { side: 3 };
    let st: Strip = Strip { length: 4, width: 5 };
    sq.area() + Area<Square>::area(sq) + Area::area(st)
}
```

The `impl` is the only way a type gets a trait. A trait writes no body:

```ck 10-traits-and-generics/trait-body/Main.ck
mod Main

// A trait declares each method by its signature alone; an impl writes the body.
// refuses: E0945: 6, 30
trait Area<T> {
    fn area(shape: T) -> Int = 0
}

fn main() -> Int = 0
```

```output 10-traits-and-generics/trait-body check
trait-body/Main.ck:6:30: error[E0945]: the trait method `area` has a body
```

A type without an impl has no method of the trait:

```ck 10-traits-and-generics/no-impl/Main.ck
mod Main

trait Area<T> {
    fn area(shape: T) -> Int
}

record Circle { r: Int }

// No impl gives Circle the trait Area.
// refuses: E0846: 13, 7
fn main() -> Int {
    let c: Circle = Circle { r: 2 };
    c.area()
}
```

```output 10-traits-and-generics/no-impl check
no-impl/Main.ck:13:7: error[E0846]: Circle has no method `area`
```

## Generic functions and records

A type parameter in angle brackets after a name makes it generic. A record or a data type may take type parameters,
and each instance, such as `Pair<u8, Int>`, is a type of its own:

```ck 10-traits-and-generics/generics/Main.ck#pair
// A record over two type parameters. Each instance, such as Pair<u8, Int>, is a type of its own.
record Pair<A, B> { first: A, second: B }

// swap works at every instance: its parameter's type binds A and B, and the call pins them from its argument.
fn swap(p: Pair<A, B>) -> Pair<B, A> = Pair { first: p.second, second: p.first }
```

A parameter's type is a pattern: a name in it that no type bears, as `A` and `B` here, binds a type parameter of the
function, and a call pins each from its arguments. The function does not declare them again.

A value parameter, `n: Size`, is a number the type carries, and a pattern names it by its part. A list's capacity is
one, its `size`, so a function over a list of any capacity binds it:

```ck 10-traits-and-generics/generics/Main.ck#count
// A value parameter is a number the type carries, here the capacity, a list's `size`. The parameter's type binds U
// to the element and n to the capacity, and each call pins both from its argument.
fn count(xs: List<U, size: n>) -> Int {
    let mut c: Int = 0;
    for x in xs {
        mut c with c + 1;
    }
    c
}
```

A type parameter that no parameter binds is declared in angle brackets after the name, and the call writes it there:

```ck 10-traits-and-generics/generics/Main.ck#written
// No parameter binds T, so the function declares it and the call writes it after the name.
fn given<T>(n: Int) -> Int = n
```

```ck 10-traits-and-generics/generics/Main.ck#main
// swap(swap(a)) is a again: its first is 3. xs fills 3 slots and "hi" 2 bytes. 3 + 3 + 2 + 4 is 12.
// returns: 12
fn main() -> Int {
    let a: Pair<u8, Int> = Pair { first: 3, second: 40 };
    let b: Pair<Int, u8> = swap(a);
    let back: Pair<u8, Int> = swap(b);
    let xs: List<Int, 5> = [7, 8, 9];
    let s: String<4> = "hi";
    back.first::<Int> + count(xs) + count(s) + given<Bool>(4)
}
```

`back.first::<Int>` widens the `u8` to an `Int`, as the last section shows.

### A type parameter gets nothing for free

An unguarded `T` is any type at all, so it has no operator and no method:

```ck 10-traits-and-generics/bare-t/Main.ck
mod Main

// T is any type, and not every type has `+`.
// refuses: E0957: 5, 23
fn twice(t: T) -> T = t + t

fn main() -> Int = twice(21)
```

```output 10-traits-and-generics/bare-t check
bare-t/Main.ck:5:23: error[E0957]: `t` is a `T`, an unguarded type parameter, which has no operator `+`: it gets nothing for free
```

A guard, written `where` after the parameters and before the result, says what `T` may be. `T is i32 or i64` lets it be
one of two types, and a match over a value of `T` tests which one it is:

```ck 10-traits-and-generics/guards/Main.ck#width
// `where T is i32 or i64` lets T be one of two types. The match tests which one t is, and each call keeps its one arm.
fn width(t: T)
    where T is i32 or i64
    -> Int {
    match t {
    | i32 => 32
    | i64 => 64
    }
}
```

```ck 10-traits-and-generics/guards/Main.ck#main
// returns: 96
fn main() -> Int = width(1::<i32>) + width(1::<i64>)
```

`1::<i32>` is the literal 1 as an `i32`. Each call fixes `T`, so each copy of `width` keeps its one arm.

`T is Area` admits every type with an impl of `Area`, and the body may call its methods:

```ck 10-traits-and-generics/trait-guard/Main.ck#bigger
// `where T is Area` admits every type with an impl of Area, and the body calls it.
fn bigger(shape: T, than: Int) where T is Area -> Bool = shape.area() > than
```

```ck 10-traits-and-generics/trait-guard/Main.ck#main
// A 3 by 3 square covers 9, more than 8, and a 1 by 5 strip covers 5, which is not. 1 + 0 is 1.
// returns: 1
fn main() -> Int {
    let mut n: Int = 0;
    if bigger(Square { side: 3 }, 8) { mut n with n + 1; }
    if bigger(Strip { length: 1, width: 5 }, 8) { mut n with n + 1; }
    n
}
```

## One impl per trait and type

A trait has one impl at each type. An impl may be generic, `impl Weigh<Option<T>>`: its head is a pattern too, so `T`
binds a type parameter, and the impl answers at every `Option`. To treat some `T` apart, its arm tests `T` with
`where`. The test is decided once per instance, while compiling:

```ck 10-traits-and-generics/specialise/Main.ck#describe
// How much a value weighs: what a trait answers for every Option.
trait Weigh<T> {
    fn weigh(x: T) -> Int
}

// One impl answers Weigh at every Option<T>. Its arm `where T is Area` tests T: inside it T is Area, so t has an area.
// Each instance decides the test once, while compiling.
impl Weigh<Option<T>> {
    fn weigh(o: Option<T>) -> Int {
        match o {
        | Some(t) where T is Area => t.area()
        | Some(t) => 1
        | None => 0
        }
    }
}
```

```ck 10-traits-and-generics/specialise/Main.ck#main
// A 3 by 4 rectangle weighs its area, 12, an Int has no area and weighs 1, and None weighs 0: 13.
// returns: 13
fn main() -> Int {
    let r: Option<Rect> = Some(Rect { width: 3, height: 4 });
    let n: Option<Int> = Some(5);
    let e: Option<Int> = None;
    r.weigh() + n.weigh() + e.weigh()
}
```

So a second impl at a type the first one covers is refused:

```ck 10-traits-and-generics/second-impl/Main.ck
mod Main

trait Weigh<T> {
    fn weigh(x: T) -> Int
}

impl Weigh<Option<T>> {
    fn weigh(o: Option<T>) -> Int = 1
}

// The impl above answers Weigh at Option<Int> already.
// refuses: E0709: 13, 6
impl Weigh<Option<Int>> {
    fn weigh(o: Option<Int>) -> Int = 2
}

fn main() -> Int = 0
```

```output 10-traits-and-generics/second-impl check
second-impl/Main.ck:13:6: error[E0709]: `Weigh<Option<Int>>` is already implemented; one impl answers each trait at each type
```

And an impl takes no guard:

```ck 10-traits-and-generics/guarded-impl/Main.ck
mod Main

trait Area<T> {
    fn area(shape: T) -> Int
}

trait Weigh<T> {
    fn weigh(x: T) -> Int
}

// An impl takes no `where`: specialise with an arm's `where` inside the one impl.
// refuses: E0946: 13, 23
impl Weigh<Option<T>> where T is Area {
    fn weigh(o: Option<T>) -> Int = 1
}

fn main() -> Int = 0
```

```output 10-traits-and-generics/guarded-impl check
guarded-impl/Main.ck:13:23: error[E0946]: an impl takes no `where`: one impl answers each trait at each type, and a type test on an arm specialises it
```

One impl per trait and type means a call never has two answers, and the place that treats a type apart is an arm you
can read inside the one impl.

## Operators are trait calls

The compiler knows no operator of its own. The stdlib's `Operators.ck` declares each one: its precedence and the
trait it calls. `a + b` is a call of `Add<A, B, R>` at the types of `a` and `b`, `a == b` of `Equals<T>`, `a < b` of
`Ord<T>`, `a ++ b` of `Concat`. `Prelude.ck` holds their impls for the numbers and the lists. An impl of your own gives
your type the operator:

```ck 10-traits-and-generics/money/Main.ck#money
// An amount of money in cents.
record Amount { cents: Int }

// `a + b` is a call of the trait Add at the types of a and b, so an impl of Add gives Amount its `+`.
impl Add<Amount, Amount, Amount> {
    fn add(a: Amount, b: Amount) -> Amount = Amount { cents: a.cents + b.cents }
}

// `==` is Equals, and `!=` its second method.
impl Equals<Amount> {
    fn equals(a: Amount, b: Amount) -> Bool = a.cents == b.cents
    fn not_equals(a: Amount, b: Amount) -> Bool = a.cents != b.cents
}
```

```ck 10-traits-and-generics/money/Main.ck#main
// 1.50 and 2.25 make 3.75: 375 cents.
// returns: 375
fn main() -> Int {
    let total: Amount = Amount { cents: 150 } + Amount { cents: 225 };
    if total == Amount { cents: 375 } { total.cents } else { 0 }
}
```

A type has the operators of the traits it has an impl of, and no others:

```ck 10-traits-and-generics/no-operator/Main.ck
mod Main

record Amount { cents: Int }

impl Add<Amount, Amount, Amount> {
    fn add(a: Amount, b: Amount) -> Amount = Amount { cents: a.cents + b.cents }
}

// Amount has an impl of Add and none of Sub, so it has `+` and no `-`.
// refuses: E0728: 12, 10
fn change(paid: Amount, price: Amount) -> Amount =
    paid - price

fn main() -> Int = 0
```

```output 10-traits-and-generics/no-operator check
no-operator/Main.ck:12:10: error[E0728]: `-` goes through `Sub`, and no impl of `Sub` takes Amount and Amount
```

## Conversion with ::<T>

`x::<T>` converts `x` into `T` where every value of `x`'s type has an exact value in `T`: a narrower integer into a
wider one, a list into one of more slots, a union into one of more sides. It loses nothing, so it never fails at run
time:

```ck 10-traits-and-generics/coerce/Main.ck#main
// `::<T>` converts a value into a type that holds every value of its own type exactly: a u8 into an Int, three slots
// into six, a String<5> into a String. 200 + 6 + 64 is 270.
// returns: 270
fn main() -> Int {
    let small: u8 = 200;
    let xs: List<Int, 3> = [1, 2, 3];
    let ys: List<Int, 6> = xs::<List<Int, 6>>;
    let word: String<5> = "hello";
    let text: String = word::<String>;
    small::<Int> + ys.len() + text.len()
}
```

A conversion that could lose something is refused, whatever the value holds:

```ck 10-traits-and-generics/narrow/Main.ck
mod Main

// A String<32> may hold 32 bytes, and a String<5> holds 5: the conversion would lose bytes. `cut` is the named step
// that drops them.
// refuses: E0715: 8, 28
fn main() -> Int {
    let long: String<32> = "hello";
    let short: String<5> = long::<String<5>>;
    short.pos()
}
```

```output 10-traits-and-generics/narrow check
narrow/Main.ck:8:28: error[E0715]: this String<size: 32> as List<byte, size: 32> has 32 slots, more than the 5 of String<size: 5> as List<byte, size: 5>
```

Dropping slots is `cut`, from [Lists and strings](09-lists-and-strings.md). Its trait, `Cut`, answers the collection's
own type with its size changed, written `C<size: n>`. A generic function names its result the same way:

```ck 10-traits-and-generics/shorten/Main.ck#shorten
// C is any collection that can be cut. `C<size: n>` is C with its size set to n, so the answer is the argument's own
// type with n slots.
fn shorten<n: Size>(c: C) where C is Collection and Cut -> C<size: n> = c.cut<n>()
```

No parameter binds `n`, so the function declares it, and the call writes it by name after the function's:

```ck 10-traits-and-generics/shorten/Main.ck#main
// xs cut to 2 is [1, 2], and "hello" cut to 3 is "hel": 2 + 3 is 5.
// returns: 5
fn main() -> Int {
    let xs: List<Int, 8> = [1, 2, 3];
    let ys: List<Int, 2> = shorten<n: 2>(xs);
    let s: String<3> = shorten<n: 3>("hello");
    ys.pos() + s.pos()
}
```
