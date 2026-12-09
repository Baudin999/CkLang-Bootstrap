# Functions

A function takes values and answers one. This chapter covers the two ways to write its body, calls through a module,
recursion and its bound, lambdas and the `Fn` type, and the mut parameter, which lends a function the caller's place.

## Two kinds of body

`fn`, the name, the parameters with their types, `->` and the type it answers. An expression body follows `=`:

```ck 05-functions/bodies/Main.ck#expression
// An expression body follows `=`: the function answers that one expression.
fn square(n: Int) -> Int = n * n
```

A block body runs its statements in order, each ended by `;`, and answers its last expression, which has no `;`:

```ck 05-functions/bodies/Main.ck#block
// A block body runs its statements in order and answers its last expression.
fn sum_of_squares(a: Int, b: Int) -> Int {
    let first: Int = square(a);
    let second: Int = square(b);
    first + second
}
```

A function that has nothing to answer answers `Unit`. Its block ends with a statement, and a call of it stands as a
statement of its own. The effects a body calls are named in its row, after `effect`; [Effects](11-effects.md) says
more.

```ck 05-functions/bodies/Main.ck#unit
// A function that answers Unit has nothing to answer: its block ends with a statement, and a call of it stands as a
// statement of its own.
fn greet(name: String) effect Console -> Unit {
    Console::line(name);
}
```

A row names the effects its own body calls, so `main`, which calls `greet` and no effect itself, names none:

```ck 05-functions/bodies/Main.ck#main
// 3 * 3 + 4 * 4 is 25.
// prints: Pythagoras
// returns: 25
fn main() -> Int {
    greet("Pythagoras");
    sum_of_squares(3, 4)
}
```

```output 05-functions/bodies run
Pythagoras
```

Only a call that answers `Unit` stands as a statement. A value no one reads is a mistake, so a call that drops one is
refused:

```ck 05-functions/dropped/Main.ck
mod Main

fn square(n: Int) -> Int = n * n

// square answers an Int, and nothing reads it, so the call is refused as a statement.
// refuses: E0863: 8, 5
fn main() -> Int {
    square(3);
    0
}
```

```output 05-functions/dropped check
dropped/Main.ck:8:5: error[E0863]: `square(3);` answers Int as i64, and a call stands as a statement only where it answers Unit
```

## Calls through a module

A function of another module is called by its path, `Module::name`, and so is a constant. The module's header,
its `.ckh`, declares what other modules may reach:

```ck 05-functions/paths/Units.ckh
mod Units

// The meters in a kilometer.
const per_km: Int = 1000;

// A distance in kilometers, in meters.
fn meters(km: Int) -> Int
```

```ck 05-functions/paths/Units.ck
mod Units

fn meters(km: Int) -> Int = km * per_km
```

```ck 05-functions/paths/Main.ck
mod Main

// 3 kilometers are 3000 meters, and 3000 / 1000 is 3: 3000 + 3 is 3003, whose low 8 bits are 187.
// returns: 3003
fn main() -> Int = Units::meters(3) + Units::meters(3) / Units::per_km
```

[Modules and headers](10-modules-and-headers.md) covers modules in full.

## Recursion and rec<N>

A function that calls itself carries a bound, `rec<N>`: the most levels of recursion one call may run. With it the
compiler knows the deepest stack the program can need. [Why CkLang](01-why.md) shows the refusal of a recursion
without one.

When the self-call is the last thing a function does, nothing waits for its answer. The call is replaced in place: the
arguments overwrite the parameters and the code jumps back to its start, as a loop does:

```ck 05-functions/recursion/Main.ck#in-place
// The greatest common divisor, by Euclid. The self-call is the last thing gcd does, so it is replaced in place: the
// arguments overwrite the parameters, and the code jumps back to its start. One frame serves every level.
fn rec<100> gcd(a: Int, b: Int) -> Int = if b == 0 { a } else { gcd(b, a % b) }
```

`ckc memory` prints the stack a program needs along its deepest chain of calls, on its last line; the lines before it
are the stdlib's own types and the program's frames. However deep `gcd` goes, it takes one frame:

```output 05-functions/recursion memory
MailTicket  size 16  align 8   mailbox Int as i64 @0, slot Int as i64 @8
Timespec  size 16  align 8   seconds i64 @0, nanoseconds i64 @8
MailboxFull  size 8  align 8   size Int as i64 @0
MonotonicClock::mock  size 16  align 8   time Int as i64 @0, sleeps Int as i64 @8
RingFull  size 8  align 8   size Int as i64 @0
StdioConsole::mock  size 1154  align 1   lines.bits @0 (2), lines.items @2 (16 x 72)
CollectionFull  size 16  align 8   free Int as i64 @0, needed Int as i64 @8
CallState::Live  size 0  align 1
CallState::Released  size 0  align 1
CallState::Answered  size 0  align 1
CallState::Flushed  size 0  align 1
Standing::Ready  size 0  align 1
Standing::Paused  size 0  align 1
Standing::Never  size 0  align 1
CallStep::Start  size 0  align 1
CallStep::Resume  size 0  align 1
IntegerBound::Overflow  size 0  align 1
IntegerBound::ShiftPastWidth  size 0  align 1
IntegerBound::DivideByZero  size 0  align 1
Option<i64>::Some  size 8  align 8   value i64 @0
Option<i64>::None  size 0  align 1
Option<byte>::Some  size 1  align 1   value byte @0
Option<byte>::None  size 0  align 1
CallState  size 1  align 1   tag u8 @0, CallState::Live @1 (0), CallState::Released @1 (0), CallState::Answered @1 (0), CallState::Flushed @1 (0)
Standing  size 1  align 1   tag u8 @0, Standing::Ready @1 (0), Standing::Paused @1 (0), Standing::Never @1 (0)
CallStep  size 1  align 1   tag u8 @0, CallStep::Start @1 (0), CallStep::Resume @1 (0)
IntegerBound  size 1  align 1   tag u8 @0, IntegerBound::Overflow @1 (0), IntegerBound::ShiftPastWidth @1 (0), IntegerBound::DivideByZero @1 (0)
Option<i64>  size 16  align 8   tag u8 @0, Option<i64>::Some @8 (8), Option<i64>::None @8 (0)
Option<byte>  size 2  align 1   tag u8 @0, Option<byte>::Some @1 (1), Option<byte>::None @1 (0)
fn main   size 0  align 1
fn euclid  size 0  align 1
fn gcd    size 0  align 1   gcd_a Int as i64 in register, gcd_b Int as i64 in register
stack     111 B   entry 16, fn main 16, fn gcd 56, crt 23
```

When something waits for the answer, here the `!`, each level keeps a frame of its own:

```ck 05-functions/stacked/Main.ck#stacked
// `!even(n - 1)` waits for the inner call's answer, so each level stacks a frame of its own.
fn rec<32> even(n: Int) -> Bool = if n <= 0 { true } else { !even(n - 1) }
```

So the stack holds 32 frames of `even`, the most its `rec<32>` allows:

```output 05-functions/stacked memory
MailTicket  size 16  align 8   mailbox Int as i64 @0, slot Int as i64 @8
Timespec  size 16  align 8   seconds i64 @0, nanoseconds i64 @8
MailboxFull  size 8  align 8   size Int as i64 @0
MonotonicClock::mock  size 16  align 8   time Int as i64 @0, sleeps Int as i64 @8
RingFull  size 8  align 8   size Int as i64 @0
StdioConsole::mock  size 1154  align 1   lines.bits @0 (2), lines.items @2 (16 x 72)
CollectionFull  size 16  align 8   free Int as i64 @0, needed Int as i64 @8
CallState::Live  size 0  align 1
CallState::Released  size 0  align 1
CallState::Answered  size 0  align 1
CallState::Flushed  size 0  align 1
Standing::Ready  size 0  align 1
Standing::Paused  size 0  align 1
Standing::Never  size 0  align 1
CallStep::Start  size 0  align 1
CallStep::Resume  size 0  align 1
IntegerBound::Overflow  size 0  align 1
IntegerBound::ShiftPastWidth  size 0  align 1
IntegerBound::DivideByZero  size 0  align 1
Option<i64>::Some  size 8  align 8   value i64 @0
Option<i64>::None  size 0  align 1
Option<byte>::Some  size 1  align 1   value byte @0
Option<byte>::None  size 0  align 1
CallState  size 1  align 1   tag u8 @0, CallState::Live @1 (0), CallState::Released @1 (0), CallState::Answered @1 (0), CallState::Flushed @1 (0)
Standing  size 1  align 1   tag u8 @0, Standing::Ready @1 (0), Standing::Paused @1 (0), Standing::Never @1 (0)
CallStep  size 1  align 1   tag u8 @0, CallStep::Start @1 (0), CallStep::Resume @1 (0)
IntegerBound  size 1  align 1   tag u8 @0, IntegerBound::Overflow @1 (0), IntegerBound::ShiftPastWidth @1 (0), IntegerBound::DivideByZero @1 (0)
Option<i64>  size 16  align 8   tag u8 @0, Option<i64>::Some @8 (8), Option<i64>::None @8 (0)
Option<byte>  size 2  align 1   tag u8 @0, Option<byte>::Some @1 (1), Option<byte>::None @1 (0)
main.evens: Int as i64  size 8  align 8
fn main   size 0  align 1   main_evens Int as i64 in register, main_i Int as i64 in register, main_for.count Int as i64 in register
fn twenty_is_even  size 0  align 1
fn even   size 0  align 1   even_n Int as i64 in register
stack     1871 B   entry 16, fn main 40, fn even 56 x 32, crt 23
```

Functions that call each other in a cycle recurse too, and each one in the cycle carries its own bound:

```ck 05-functions/mutual/Main.ck
mod Main

// even calls odd and odd calls even: each function in the cycle carries its own bound.
fn rec<10> even(n: Int) -> Bool = if n <= 0 { true } else { odd(n - 1) }

fn rec<10> odd(n: Int) -> Bool = if n <= 0 { false } else { even(n - 1) }

// 1, 3, 5 and 7 are the odd numbers below 9.
// returns: 4
fn main() -> Int {
    let mut count: Int = 0;
    for i in 9 {
        if odd(i) {
            mut count with count + 1;
        }
    }
    count
}
```

A bound on a function that never calls itself claims a recursion the code does not make, and Law 4 refuses it:

```ck 05-functions/rec-unused/Main.ck
mod Main

// twice never calls itself, so its `rec<8>` claims a recursion the code does not make.
// refuses: E0902: 5, 8
fn rec<8> twice(n: Int) -> Int = n + n

fn main() -> Int = twice(21)
```

```output 05-functions/rec-unused check
rec-unused/Main.ck:5:8: error[E0902]: `twice` declares `rec<8>` but no instance of it, the function at the types a call runs it at, ever reaches itself, directly or through other functions; a declared bound must match what the function does
```

## Lambdas and Fn

`Fn(Int) -> Int` is the type of a function that takes an `Int` and answers an `Int`. A parameter of that type is
called like any function. A lambda, `k => k + 1`, is a function written where it is passed:

```ck 05-functions/lambdas/Main.ck#apply
// `Fn(Int) -> Int` is the type of a function that takes an Int and answers an Int.
fn apply(f: Fn(Int) -> Int, n: Int) -> Int = f(n)

// A lambda is a function written where it is passed: `k => k + 1`.
test fn a_lambda_is_passed() -> Unit = Assert::that(apply(k => k + 1, 41) == 42)
```

A named function goes where a `Fn` goes, by its name:

```ck 05-functions/lambdas/Main.ck#named
fn double(n: Int) -> Int = n * 2

// A named function goes where a Fn goes.
test fn a_function_is_passed_by_name() -> Unit = Assert::that(apply(double, 21) == 42)
```

A lambda reads the names around it, here the parameter `step`:

```ck 05-functions/lambdas/Main.ck#capture
// A lambda reads the names around it: `step` is a parameter of `shifted`.
fn shifted(step: Int, n: Int) -> Int = apply(k => k + step, n)

test fn a_lambda_reads_its_scope() -> Unit = Assert::that(shifted(10, 5) == 15)
```

Several parameters go in parentheses, `(a, b) => ...`, none is `() => ...`, and a block body follows the arrow like
any other:

```ck 05-functions/lambdas/Main.ck#forms
// Two parameters go in parentheses, and a block body follows the arrow.
fn combine(f: Fn(Int, Int) -> Int) -> Int = f(6, 7)

test fn two_parameters_and_a_block() -> Unit {
    let product: Int = combine((a, b) => {
        let p: Int = a * b;
        p
    });
    Assert::that(product == 42)
}

// A lambda of no parameters is written `() => ...`.
fn call(f: Fn() -> Int) -> Int = f()

test fn no_parameters() -> Unit = Assert::that(call(() => 42) == 42)
```

```output 05-functions/lambdas test
ok    lambdas::a_lambda_is_passed
ok    lambdas::a_function_is_passed_by_name
ok    lambdas::a_lambda_reads_its_scope
ok    lambdas::two_parameters_and_a_block
ok    lambdas::no_parameters
tests: 5 passed, 0 failed
```

A lambda goes straight into a call, and a `let` that would keep one is refused:

```ck 05-functions/lambda-stored/Main.ck
mod Main

fn apply(f: Fn(Int) -> Int, n: Int) -> Int = f(n)

// A lambda goes straight into a call, so a `let` that keeps one is refused.
// refuses: E0942: 8, 14
fn main() -> Int {
    let inc: Fn(Int) -> Int = k => k + 1;
    apply(k => k + 1, 41)
}
```

```output 05-functions/lambda-stored check
lambda-stored/Main.ck:8:14: error[E0942]: `Fn(Int) -> Int` is the type of a lambda, which is passed straight into a call and never stored
```

A lambda reads the scope around it and never writes it:

```ck 05-functions/lambda-writes/Main.ck
mod Main

fn apply(f: Fn(Int) -> Int, n: Int) -> Int = f(n)

// A lambda reads the scope around it and never writes it, so the write of `calls` is refused.
// refuses: E0789: 10, 13
fn main() -> Int {
    let mut calls: Int = 0;
    apply(k => {
        mut calls with calls + 1;
        k
    }, 41)
}
```

```output 05-functions/lambda-writes check
lambda-writes/Main.ck:10:13: error[E0789]: `calls` lies outside this lambda, which reads the scope around it and never writes it
```

## Mut parameters

A `mut` parameter is the caller's place, lent for the call: the function writes it where it
lies, and the caller sees the write after the call.

```ck 05-functions/mut-param/Main.ck#account
record Account { balance: Int }

// A mut parameter is the caller's place, lent for the call: deposit writes the account where it lies.
fn deposit(mut account: Account, amount: Int) -> Unit {
    mut account.balance with account.balance + amount;
}
```

The caller passes a place it may write, a `let mut`:

```ck 05-functions/mut-param/Main.ck#main
// The caller passes a place it may write, a `let mut`, and sees the write after the call.
// returns: 42
fn main() -> Int {
    let mut savings: Account = Account { balance: 30 };
    deposit(savings, 12);
    savings.balance
}
```

A plain `let` is no such place, so it cannot be lent:

```ck 05-functions/mut-param-place/Main.ck
mod Main

record Account { balance: Int }

fn empty(mut account: Account) -> Unit {
    mut account.balance with 0;
}

// `savings` is a plain let, which nothing may write, so it cannot be lent to a mut parameter.
// refuses: E0788: 13, 11
fn main() -> Int {
    let savings: Account = Account { balance: 10 };
    empty(savings);
    savings.balance
}
```

```output 05-functions/mut-param-place check
mut-param-place/Main.ck:13:11: error[E0788]: `savings` is not declared `mut`, so no write changes it
```

A `Fn` type has no mut parameter: a call through a `Fn` lends no place. So a function with a mut parameter is no `Fn`,
and passing it as one is refused:

```ck 05-functions/mut-param-fn/Main.ck
mod Main

record Account { balance: Int }

fn bump(mut account: Account) -> Unit {
    mut account.balance with account.balance + 1;
}

fn each(f: Fn(Account) -> Unit, account: Account) -> Unit {
    f(account);
}

// bump writes the place it is lent, and a Fn has no mut parameter, so bump is passed as no Fn.
// refuses: E0987: 17, 10
fn main() -> Int {
    let account: Account = Account { balance: 1 };
    each(bump, account);
    account.balance
}
```

```output 05-functions/mut-param-fn check
mut-param-fn/Main.ck:17:10: error[E0987]: `bump` has the mut parameter `account`, which no `Fn` type has, so it is passed as no `Fn`
```

[Control flow](06-control-flow.md) comes next: `if`, `match` and the loops.
