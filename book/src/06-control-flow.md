# Control flow

CkLang has `if` and `match` to choose, `for` and `while<n>` to repeat, and `is` to test what a value is. `if` and
`match` are values or statements by where they stand, and every loop has a bound the compiler knows.

## if

An `if` with an `else` is a value. Each branch is a block, and both answer the same type:

```ck 06-control-flow/if/Main.ck#value
// An `if` with an `else` is a value: each branch answers one of the same type.
fn larger(a: Int, b: Int) -> Int = if a > b { a } else { b }
```

`else if` chains tests, and the first one that holds picks its branch:

```ck 06-control-flow/if/Main.ck#chain
// An `else if` chain tests in order, and the first test that holds picks its branch.
fn grade(score: Int) -> Int {
    if score >= 90 {
        1
    } else if score >= 70 {
        2
    } else {
        3
    }
}
```

An `if` whose value nothing reads is a statement, and needs no `else`:

```ck 06-control-flow/if/Main.ck#statement
// An `if` whose value nothing reads is a statement, and needs no `else`.
fn capped(n: Int) -> Int {
    let mut out: Int = n;
    if out > 100 {
        mut out with 100;
    }
    out
}
```

An `if` without an `else` has no value when its test fails, so it cannot stand where a value is wanted:

```ck 06-control-flow/if-no-else/Main.ck
mod Main

// Without an `else` the `if` has no value when its test fails, so a `let` cannot take it.
// refuses: E0719: 6, 18
fn sign(n: Int) -> Int {
    let s: Int = if n > 0 { 1 };
    s
}

fn main() -> Int = sign(5)
```

```output 06-control-flow/if-no-else check
if-no-else/Main.ck:6:18: error[E0719]: this `if` has no `else`, so it has no value when its condition is false
```

## match

A `match` tests one value against arms, `| pattern => body`, in order, and runs the first that fits. Over a number its
arms are literals, and its last arm binds every other value with a name and a type, `| n: Int =>`:

```ck 06-control-flow/match/Main.ck#number
// A match over a number tests its literal arms in order, and its last arm binds every other value, here as `n`.
fn ordinal(day: Int) -> Int =
    match day {
    | 1 => 100
    | 2 => 200
    | n: Int => n
    }
```

Over a `Char` the arms are char literals, and the last arm is `_`, which binds every other value and is never read:

```ck 06-control-flow/match/Main.ck#char
// A match over a Char takes char literals, and ends with `_`, a binding no code reads.
fn kind(c: Char) -> Int =
    match c {
    | 'a' => 1
    | 'e' => 1
    | ' ' => 0
    | _ => 2
    }
```

A match whose value nothing reads is a statement: each arm does its work, and `{}` is an arm that does nothing.

```ck 06-control-flow/match/Main.ck#statement
// A match whose value nothing reads is a statement: each arm runs for what it does.
fn vowels(text: List<Char, size: 8>) -> Int {
    let mut count: Int = 0;
    for c in text {
        match kind(c) {
        | 1 => mut count with count + 1
        | _ => {}
        }
    }
    count
}
```

```output 06-control-flow/match test
ok    match::ordinals
ok    match::weights
ok    match::kinds
ok    match::counts_vowels
tests: 4 passed, 0 failed
```

A match covers every value of its subject, or it is refused. Over a number, the compiler does not yet prove that a
set of literal arms covers every value. The `u8` case shows it: `n rem 2` of a `u8` can only be 0 or 1, and the
arms 0 and 1 still do not cover it, so the last arm binds the whole value:

```ck 06-control-flow/match-incomplete/Main.ck
mod Main

// 0 and 1 are every value `n rem 2` can be of a u8, but the compiler does not prove it yet, so the match needs a last
// arm that binds the whole value.
// refuses: E0719: 7, 5
fn parity(n: u8) -> Int =
    match n rem 2 {
    | 0 => 0
    | 1 => 1
    }

fn main() -> Int = parity(3)
```

```output 06-control-flow/match-incomplete check
match-incomplete/Main.ck:7:5: error[E0719]: this match on u8 covers every value only when its last arm binds the whole value
```

A `Bool` has two values, so a match on one names both:

```ck 06-control-flow/match/Main.ck#bool
// A match over a Bool names both its values.
fn weight(heavy: Bool) -> Int =
    match heavy {
    | true => 10
    | false => 1
    }
```

A catch-all arm over a `Bool` is refused:

```ck 06-control-flow/match-bool/Main.ck
mod Main

// A Bool has two values, so a match on one names both, and a catch-all arm is refused.
// refuses: E0793: 8, 7
fn weight(b: Bool) -> Int =
    match b {
    | true => 1
    | _ => 0
    }

fn main() -> Int = weight(true)
```

```output 06-control-flow/match-bool check
match-bool/Main.ck:8:7: error[E0793]: this match is on Bool, which is closed: its arms name its values, `true` and `false`, and this arm names neither
```

A match over a data type names its variants, as `is` does below. [Data and unions](07-data-and-unions.md) covers
it, with the patterns that read a variant's fields.

## for

`for x in xs` visits each filled slot of a list, in slot order. The list's size bounds the loop, so the loop needs no
bound of its own:

```ck 06-control-flow/for/Main.ck#list
// `for x in xs` visits each filled slot of a list, in order. The list's size bounds the loop, so it needs no bound of
// its own.
fn sum(xs: List<Int, size: 8>) -> Int {
    let mut total: Int = 0;
    for x in xs {
        mut total with total + x;
    }
    total
}
```

A list's elements are known only as the program runs, so the proofs cannot show that `total + x` fits an `Int`.
`ckc check` warns with E0795, and the sum carries a check at run time; [The ckc tool](03-the-ckc-tool.md) shows what
it does:

```output 06-control-flow/for check
ckc: for is clean
for/Main.ck:9:24: warning[E0795]: `total + x` may overflow `i64`, and the program crashes at run time if it does
for/Main.ck:20:24: warning[E0795]: `total + x * i` may overflow `i64`, and the program crashes at run time if it does
for/Main.ck:20:32: warning[E0795]: `x * i` may overflow `i64`, and the program crashes at run time if it does
for/Main.ck:48:20: warning[E0795]: `triangle() + sum([1, 2, 3, 4, 5, 6])` may overflow `i64`, and the program crashes at run time if it does
```

`for (x, i) in xs` binds each element and the index of its slot:

```ck 06-control-flow/for/Main.ck#index
// `for (x, i) in xs` binds each element and the index of its slot.
fn weighted(xs: List<Int, size: 8>) -> Int {
    let mut total: Int = 0;
    for (x, i) in xs {
        mut total with total + x * i;
    }
    total
}
```

`for i in n` counts `i` from 0 to n - 1. n is a positive integer known when the program is compiled, such as a
constant:

```ck 06-control-flow/for/Main.ck#count
// The rows of a triangle of stacked coins.
const rows: Int = 6;

// `for i in rows` counts i from 0 to rows - 1: the coins of every row added up.
fn triangle() -> Int {
    let mut total: Int = 0;
    for i in rows {
        mut total with total + i + 1;
    }
    total
}
```

```output 06-control-flow/for test
for/Main.ck:9:24: warning[E0795]: `total + x` may overflow `i64`, and the program crashes at run time if it does
for/Main.ck:20:24: warning[E0795]: `total + x * i` may overflow `i64`, and the program crashes at run time if it does
for/Main.ck:20:32: warning[E0795]: `x * i` may overflow `i64`, and the program crashes at run time if it does
for/Main.ck:48:20: warning[E0795]: `triangle() + sum([1, 2, 3, 4, 5, 6])` may overflow `i64`, and the program crashes at run time if it does
ok    for::sums
ok    for::weights_by_index
ok    for::counts
tests: 3 passed, 0 failed
```

n may also be an integer value parameter, such as the size `n` of a `List<Int, size: n>`, which the parameter's type
binds. Each call pins it, so each call counts to its own list's size. [Traits and generics](09-traits-and-generics.md) covers value parameters:

```ck 06-control-flow/for-size/Main.ck#fill
// `n` is the size of the list, a value parameter each call pins, so `for i in n` counts to the size of the list passed:
// 3 rounds for a List<Int, 3>, 5 for a List<Int, 5>.
fn fill(mut xs: List<Int, size: n>) -> Unit {
    for i in n {
        mut xs[i] with i::<Int> * 10;
    }
}
```

A plain `Int` parameter is known only at run time and would leave the loop without a bound, so it is refused:

```ck 06-control-flow/for-unknown/Main.ck
mod Main

// `for i in n` over a parameter has no count known at compile time, so it is refused.
// refuses: E0812: 7, 14
fn triangle(n: Int) -> Int {
    let mut total: Int = 0;
    for i in n {
        mut total with total + i + 1;
    }
    total
}

fn main() -> Int = triangle(6)
```

```output 06-control-flow/for-unknown check
for-unknown/Main.ck:7:14: error[E0812]: this is Int as i64, and a `for` iterates a sized list, a positive integer known at compile time or an integer value parameter
```

A plain `for` reads the list it walks and never writes it:

```ck 06-control-flow/for-writes/Main.ck
mod Main

// A plain `for` reads the list it walks and never writes it, so the write of `xs[i]` is refused.
// refuses: E0772: 8, 13
fn main() -> Int {
    let mut xs: List<Int, 4> = [1, 2, 3];
    for (x, i) in xs {
        mut xs[i] with x * x;
    }
    xs.pos()
}
```

```output 06-control-flow/for-writes check
for-writes/Main.ck:8:13: error[E0772]: `xs` is the list this `for` walks, which reads it and never writes it, so its body cannot write `xs[i]`
```

## mut for

`mut for` changes the list it walks. Its loop variable is the element where it lies, and its body is an imperative
region, as `mut { }` is in [Values and types](04-values-and-types.md): a write is `name = value;`, to the element and to
any `let mut` around it:

```ck 06-control-flow/mut-for/Main.ck#mut-for
record Player { score: Int, bonus: Int }

// In a `mut for` the loop variable is the element where it lies, and the body writes with `=`: each player's score
// doubles in place, and `given` counts the bonuses handed out.
fn reward(mut players: List<Player, size: 4>) -> Int {
    let mut given: Int = 0;
    mut for p in players {
        p.score = p.score * 2;
        if p.score > 50 {
            p.bonus = 5;
            given = given + 1;
        }
    }
    given
}
```

```ck 06-control-flow/mut-for/Main.ck#main
// 10, 30 and 40 double to 20, 60 and 80, and the two players past 50 get a bonus of 5: 2 bonuses given, and
// 2 + 20 + 65 + 85 is 172.
// returns: 172
fn main() -> Int {
    let mut players: List<Player, 4> = [
        Player { score: 10, bonus: 0 },
        Player { score: 30, bonus: 0 },
        Player { score: 40, bonus: 0 }
    ];
    let given: Int = reward(players);
    let mut total: Int = given;
    for p in players {
        mut total with total + p.score + p.bonus;
    }
    total
}
```

## while<n>

`while<n> test { body }` runs its body while the test holds, at most n rounds:

```ck 06-control-flow/while/Main.ck#while
// `while<n>` runs its body while its test holds, at most n times: the steps from n to 1 of the Collatz sequence.
fn collatz(start: Int) -> Int {
    let mut n: Int = start;
    let mut steps: Int = 0;
    while<1000> n != 1 {
        if n rem 2 == 0 {
            mut n with n / 2;
        } else {
            mut n with 3 * n + 1;
        }
        mut steps with steps + 1;
    }
    steps
}
```

The proofs count on the bound. `ckc flow` shows that `steps + 1` fits because the loop runs at most 1000 rounds:

```output 06-control-flow/while flow
collatz 8:5 the count of while<1000> n != 1 fits -9223372036854775808 to 9223372036854775807  proven: the value lies in 1 to 1000 by a loop moves the count of while<1000> n != 1 by 1 on each pass; the test while<1000> n != 1 at 8:5
collatz 9:18 2 is not 0  proven: the value is 2
collatz 10:24 n / 2 fits -9223372036854775808 to 9223372036854775807  proven: the value lies in -4611686018427387904 to 4611686018427387903 by start holds -9223372036854775808 to 9223372036854775807 by its type; the check of 3 * n + 1 at 12:24
collatz 10:28 2 is not 0  proven: the value is 2
collatz 12:24 3 * n fits -9223372036854775808 to 9223372036854775807  proven at every call
collatz 12:24 3 * n + 1 fits -9223372036854775808 to 9223372036854775807  proven at every call
collatz 14:24 steps + 1 fits -9223372036854775808 to 9223372036854775807  proven: the value lies in 1 to 1001 by a loop moves steps by 1 on each pass; a loop moves steps by 1 on each of at most 1000 passes; the test while<1000> n != 1 at 8:5
collatz requires 3 * n fits i64
collatz requires 3 * n + 1 fits i64
main 25:20 collatz(27) for collatz requires 3 * n fits i64  proven: the value lies in 15 to 9231
main 25:20 collatz(27) for collatz requires 3 * n + 1 fits i64  proven: the value lies in 16 to 9232
six_takes_eight_steps 21:56 collatz(6) for collatz requires 3 * n fits i64  proven: the value lies in 9 to 15
six_takes_eight_steps 21:56 collatz(6) for collatz requires 3 * n + 1 fits i64  proven: the value lies in 10 to 16
```

There is no loop without a bound:

```ck 06-control-flow/while-unbounded/Main.ck
mod Main

// A `while` must name the most rounds it may run, so one without a bound is refused.
// refuses: E0123: 7, 5
fn main() -> Int {
    let mut n: Int = 0;
    while n < 3 {
        mut n with n + 1;
    }
    n
}
```

```output 06-control-flow/while-unbounded check
while-unbounded/Main.ck:7:5: error[E0123]: a `while` loop must declare its iteration bound: `while<N>` — there is no unbounded loop; indefinite work is a scheduled actor
```

## is and narrowing

`value is Variant` tests which variant of a data type a value holds. Here a `Shape` is one of three variants, and
[Data and unions](07-data-and-unions.md) shows how to declare such a type:

```ck 06-control-flow/is/Main.ck#shape
data Shape { | Circle { r: Int } | Square { side: Int } | Dot }
```

Inside the branch of `if s is Circle`, `s` is a `Circle`, so the branch reads its field `r`. This is narrowing:

```ck 06-control-flow/is/Main.ck#narrow
// In the branch of `if s is Circle`, s is a Circle, so `s.r` reads its radius.
fn radius(s: Shape) -> Int = if s is Circle { s.r } else { 0 }
```

The `else` narrows too: it holds what is left, so its match names just those variants:

```ck 06-control-flow/is/Main.ck#else
// The else of `if s is Dot` holds what is left, a Circle or a Square, and its match names those two alone.
fn width(s: Shape) -> Int {
    if s is Dot {
        0
    } else {
        match s {
        | Circle { r } => 2 * r
        | Square { side } => side
        }
    }
}
```

`is not` negates the test, and an `is` test is a `Bool` like any other:

```ck 06-control-flow/is/Main.ck#bool
// `s is not Dot` negates the test, and an `is` test is a Bool like any other.
fn solid(s: Shape) -> Bool = s is not Dot
```

```output 06-control-flow/is test
is/Main.ck:19:27: warning[E0795]: `2 * r` may overflow `i64`, and the program crashes at run time if it does
is/Main.ck:39:20: warning[E0795]: `width(Shape::Circle { r: 20 }) + width(Shape::Square { side: 2 })` may overflow `i64`, and the program crashes at run time if it does
ok    is::radii
ok    is::widths
ok    is::solids
tests: 3 passed, 0 failed
```

Only a name that cannot change narrows: a parameter or a `let`. A `let mut` may be written between the test and the
read, so no test narrows it:

```ck 06-control-flow/is-mut/Main.ck
mod Main

data Shape { | Circle { r: Int } | Dot }

// A `let mut` may change between the test and the read, so no test narrows it, and the read of `r` is refused.
// refuses: E0775: 10, 22
fn main() -> Int {
    let mut s: Shape = Shape::Circle { r: 2 };
    mut s with Shape::Dot;
    if s is Circle { s.r } else { 0 }
}
```

```output 06-control-flow/is-mut check
is-mut/Main.ck:10:22: error[E0775]: `s` is a `let mut`, which can change, so no test narrows it to one variant of Shape to read `r` from
```
