# Proofs and bounds

Every operation that could fail at run time is a claim: a sum that may pass the largest integer, a divisor that may
be 0, an index that may lie past a list, a narrowing into a smaller integer, a recursion that may go deeper than its
bound. The compiler takes each claim and does one of three things:

- it proves the claim from the program, and the operation runs with no check;
- it refuses the program, when the claim fails or must never be checked at run time;
- it keeps a check, which crashes the run on purpose if the claim fails, and for arithmetic it warns.

This chapter goes through each kind of claim, and shows how to read `ckc flow`, which prints every claim and what
became of it.

## Narrowing into a smaller integer

`x::<T>` turns a value into the type `T`. Into a wider type it always fits. Into a narrower one, such as an `Int`
into a `u8`, it holds only when the compiler proves the value fits. There is no check at run time for a narrowing:
it is proven, or the program is refused.

```ck 15-proofs-and-bounds/narrow-refused/Main.ck
mod Main

// A level as one byte. Not every Int is a u8, so every call must pass one that is.
fn level(reading: Int) -> u8 = reading::<u8>

// 300 is past 255, the largest u8.
// refuses: E0840: 8, 20
fn main() -> Int = level(300)::<Int>
```

```output 15-proofs-and-bounds/narrow-refused check --verbose
narrow-refused/Main.ck:8:20: error[E0840]: `reading` in `level` never fits `u8` by the values `level(300)` passes: the proofs know it lies at 300, outside 0 to 255

8 | fn main() -> Int = level(300)::<Int>
  |                    ^^^^^^^^^^

Test that it lies from 0 to 255 before it, or keep it in a type that holds it.
```

`level` cannot know its `reading`, so the narrowing becomes what `level` requires of each caller, and the refusal
lands at the call that breaks it. The help says the two ways out. The first is a test before the narrowing:

```ck 15-proofs-and-bounds/narrow-proven/Main.ck
mod Main

// A level as one byte. The test keeps reading in 0 to 255, so the narrowing always fits.
fn level(reading: Int) -> u8 {
    if reading >= 0 && reading <= 255 { reading::<u8> } else { 255 }
}

// 300 is past the test and answers 255; 42 fits and answers itself. 255 - 255 + 42 is 42.
// returns: 42
fn main() -> Int = (level(300))::<Int> - 255 + (level(42))::<Int>
```

```output 15-proofs-and-bounds/narrow-proven flow
main 10:20 (level(300))::<Int> - 255 fits -9223372036854775808 to 9223372036854775807  proven: the value is 0 by a call of level returns 0 to 255 by its result type
main 10:20 (level(300))::<Int> - 255 + (level(42))::<Int> fits -9223372036854775808 to 9223372036854775807  proven: the value lies in 42 to 255 by a call of level returns 0 to 255 by its result type
level 5:41 reading fits 0 to 255  proven: the value lies in 0 to 255 by the test reading >= 0 at 5:8; the test reading <= 255 at 5:24
```

## Reading ckc flow

Each line of `ckc flow` is one claim:

```text
level 5:41 reading fits 0 to 255  proven: the value lies in 0 to 255 by the test reading >= 0 at 5:8; ...
```

It reads: in the function `level`, at line 5 and column 41, the claim that `reading` fits 0 to 255. After two spaces
comes the verdict. `proven:` names the fact that proves it, here the two tests on the path before it, each with its
place, and no check is left in the binary. The other verdicts are `checked at run time`, where the check stays, and
`proven at every call`, where the function passes the claim to its callers and each call proves it.

The two `main` lines are the subtractions and the addition in `main`. Every arithmetic operation is a claim that its
answer fits its type, `-9223372036854775808 to 9223372036854775807` for an `Int`. Here `level` answers a `u8`, so the
proofs know each call answers 0 to 255, and the arithmetic fits.

## Overflow: proven, or checked

An addition the proofs cannot bound keeps its check, and `ckc check` warns where it stands. Here are two sums of four
numbers. The first adds bytes, the second Ints:

```ck 15-proofs-and-bounds/sum/Main.ck
mod Main

// Four bytes added up: each is at most 255, so the sum is at most 1020.
fn bytes(levels: List<u8, size: 4>) -> Int {
    let mut sum: Int = 0;
    for level in levels {
        mut sum with sum + level::<Int>;
    }
    sum
}

// Four Ints added up: two of them may already pass the largest Int.
fn words(levels: List<Int, size: 4>) -> Int {
    let mut sum: Int = 0;
    for level in levels {
        mut sum with sum + level;
    }
    sum
}

// 10 + 11 is 21 either way.
// returns: 42
fn main() -> Int = if bytes([10, 11]) == words([10, 11]) { 42 } else { 0 }
```

```output 15-proofs-and-bounds/sum check
ckc: sum is clean
sum/Main.ck:16:22: warning[E0795]: `sum + level` may overflow `i64`, and the program crashes at run time if it does
```

The program builds: a warning names a check that stays, and an error stops the build. `ckc flow` shows why one sum
is proven and the other is not:

```output 15-proofs-and-bounds/sum flow
bytes 6:5 the count of for level in levels fits -9223372036854775808 to 9223372036854775807  proven: the value lies in 1 to 4 by a loop moves the count of for level in levels by 1 on each of at most 4 passes; the test for level in levels at 6:5
bytes 7:22 sum + level::<Int> fits -9223372036854775808 to 9223372036854775807  proven: the value lies in 0 to 1275 by a loop moves sum by 0 to 255 on each of at most 4 passes; a load of a u8 place holds 0 to 255 by its type; the test for level in levels at 6:5
words 15:5 the count of for level in levels fits -9223372036854775808 to 9223372036854775807  proven: the value lies in 1 to 4 by a loop moves the count of for level in levels by 1 on each of at most 4 passes; the test for level in levels at 15:5
words 16:22 sum + level fits -9223372036854775808 to 9223372036854775807  checked at run time
sum/Main.ck:16:22: warning[E0795]: `sum + level` may overflow `i64`, and the program crashes at run time if it does
```

Each loop keeps a count of its passes, and the count is a claim too. It starts at 0 and the loop moves it by 1 on
each pass, which bounds it from below, and the test `for level in levels` bounds it by the list's 4 slots from above:
adding 1 to it never overflows and carries no check. In `bytes` the proofs know each byte lies in 0 to 255 by
its type, so the loop moves `sum` by 0 to 255 on each pass: it never falls below its start, 0, and over at most 4
passes it stays far inside an `Int`, so its check is gone. In `words` each item may be any `Int`, so the check stays.

To remove a check, give the proofs what they need: a narrower type, as `bytes` has, or a test before the operation.

## Division by zero

A division claims its divisor is not 0, and the claim travels to the callers like any other:

```ck 15-proofs-and-bounds/divide/Main.ck
mod Main

// A total shared out in equal parts.
fn share(total: Int, parts: Int) -> Int = total / parts

// The same, with a test that rules out 0 parts.
fn share_safely(total: Int, parts: Int) -> Int = if parts != 0 { total / parts } else { 0 }

// The probe answers 1, so each share is the whole: 42 and 42.
// returns: 42
fn main() effect Sensor -> Int {
    let parts: Int = Sensor::slot();
    if share(42, parts) == share_safely(42, parts) { 42 } else { 0 }
}
```

`Sensor::slot()` is an operation of an effect, `Sensor`, which the listing declares in a header of its own:

```ck 15-proofs-and-bounds/divide/Sensors.ckh
mod Sensors

// What the program reads from the probe it runs on.
effect Sensor {
    fn slot() -> Int
}
```

The module `Probe` provides it:

```ck 15-proofs-and-bounds/divide/Probe.ck
mod Probe provides Sensor

// The probe this program runs on answers slot 1.
fn slot() -> Int = 1
```

What an effect answers comes from the world, so the proofs know it only by its type, any `Int`, whatever its
provider's body says. That is the honest model of input.

```output 15-proofs-and-bounds/divide check
ckc: divide is clean
divide/Main.ck:13:8: warning[E0796]: the divisor `parts` in `share` of `i64` may be 0 by the values `share(42, parts)` passes, and the program crashes at run time if it is
```

The warning lands at the call that cannot prove the claim, and names the claim and its function. `share_safely`
proves it with its own test, so its call needs nothing.

`ckc flow` shows the whole trail:

```output 15-proofs-and-bounds/divide flow
share 4:43 total / parts fits -9223372036854775808 to 9223372036854775807  proven at every call
share 4:51 parts is not 0  checked at run time
share_safely 7:66 total / parts fits -9223372036854775808 to 9223372036854775807  proven at every call
share_safely 7:74 parts is not 0  proven: the value lies in -9223372036854775808 to 9223372036854775807 but 0 by parts holds -9223372036854775808 to 9223372036854775807 by its type; the test parts != 0 at 7:53
share requires parts is not 0
share requires total / parts fits i64
share_safely requires total / parts fits i64
main 13:8 share(42, parts) for share requires parts is not 0  checked at run time
main 13:8 share(42, parts) for share requires total / parts fits i64  proven: the value lies in -42 to 42 by parts holds -9223372036854775808 to 9223372036854775807 by its type; the check of parts at 4:51
main 13:28 share_safely(42, parts) for share_safely requires total / parts fits i64  proven: the value lies in -42 to 42 by parts holds -9223372036854775808 to 9223372036854775807 by its type; the test parts != 0 at 7:53
divide/Main.ck:13:8: warning[E0796]: the divisor `parts` in `share` of `i64` may be 0 by the values `share(42, parts)` passes, and the program crashes at run time if it is
```

A division makes two claims: that the divisor is not 0, and that the quotient fits its type. Both functions pass the
second to their callers, `proven at every call`, and `main` proves it with the 42 it passes: the quotient lies in
-42 to 42. `share` passes the first on too, `share requires parts is not 0`, and `main` cannot prove it, so the check
runs. In `share_safely` the test `parts != 0` proves it where it stands.

## List bounds

A read `xs[i]` claims that `i` lies inside the list's capacity. A known index past it is refused, as the chapter on
[memory](14-memory.md) shows. An index the proofs bound by tests needs no check. Any other index keeps a check that
crashes the run when the index lies outside the capacity:

```ck 15-proofs-and-bounds/index/Main.ck
mod Main

// The level in slot i, or 0. The test keeps i inside the list.
fn guarded(levels: List<Int, size: 4>, i: Int) -> Int {
    if i >= 0 && i < levels.len() {
        match levels[i] { | Some(v) => v | None => 0 }
    } else {
        0
    }
}

// The level in slot i, or 0. Nothing here keeps i inside the list.
fn bare(levels: List<Int, size: 4>, i: Int) -> Int = match levels[i] { | Some(v) => v | None => 0 }

// The probe answers slot 1, which holds 20, so both functions answer 20.
// returns: 42
fn main() effect Sensor -> Int {
    let levels: List<Int, 4> = [10, 20, 12];
    let at: Int = Sensor::slot();
    if guarded(levels, at) == bare(levels, at) { 42 } else { 0 }
}
```

```output 15-proofs-and-bounds/index flow
guarded 6:15 levels[i] inside 4  proven: the index lies in 0 to 3 by the test i >= 0 at 5:8; the test i < levels.len() at 5:18
bare 13:60 levels[i] inside 4  checked at run time
bare requires levels[i] inside 4
main 20:31 bare(levels, at) for bare requires levels[i] inside 4  checked at run time
```

`levels.len()` is the capacity, 4. The line `bare requires levels[i] inside 4` is a requirement: `bare` cannot prove
its claim, so it hands it to its callers. The last line says how `main`'s call meets it: it cannot, since `at` comes
from the world, and the check runs.

A slot inside the capacity may still be empty, and that is no failure: the read answers `None`.

A test may bound a sum of the index rather than the index itself. This loop compares each level with the one after
it:

```ck 15-proofs-and-bounds/neighbours/Main.ck
mod Main

// How often a level rises above the one before it. The test keeps the next slot, i + 1, inside the list.
fn rises(levels: List<Int, size: 4>) -> Int {
    let mut count: Int = 0;
    let mut i: Int = 0;
    while<3> i + 1 < levels.len() {
        let here: Int = match levels[i] { | Some(v) => v | None => 0 };
        let next: Int = match levels[i + 1] { | Some(v) => v | None => 0 };
        if next > here { mut count with count + 1; }
        mut i with i + 1;
    }
    count
}

// 10 to 20 rises, 20 to 12 falls, and 12 to 30 rises: 2.
// returns: 2
fn main() -> Int = rises([10, 20, 12, 30])
```

```output 15-proofs-and-bounds/neighbours flow
rises 7:5 the count of while<3> i + 1 < levels.len() fits -9223372036854775808 to 9223372036854775807  proven: the value lies in 1 to 3 by a loop moves the count of while<3> i + 1 < levels.len() by 1 on each of at most 3 passes; the test while<3> i + 1 < levels.len() at 7:5
rises 7:14 i + 1 fits -9223372036854775808 to 9223372036854775807  proven: the value lies in 1 to 4 by a loop moves i by 1 on each of at most 3 passes; the test i + 1 < levels.len() at 7:14
rises 8:31 levels[i] inside 4  proven: the index lies in 0 to 2 by a loop moves i by 1 on each of at most 3 passes; the test i + 1 < levels.len() at 7:14
rises 9:31 levels[i + 1] inside 4  proven: the index lies in 1 to 3 by a loop moves i by 1 on each of at most 3 passes; the test i + 1 < levels.len() at 7:14
rises 9:38 i + 1 fits -9223372036854775808 to 9223372036854775807  proven: the value lies in 1 to 3 by a loop moves i by 1 on each of at most 3 passes; the test i + 1 < levels.len() at 7:14
rises 10:41 count + 1 fits -9223372036854775808 to 9223372036854775807  proven: the value lies in 1 to 4 by a loop moves count by 0 to 1 on each of at most 3 passes; the test while<3> i + 1 < levels.len() at 7:5
rises 11:20 i + 1 fits -9223372036854775808 to 9223372036854775807  proven: the value lies in 1 to 3 by a loop moves i by 1 on each of at most 3 passes; the test i + 1 < levels.len() at 7:14
```

`i` starts at 0 and the loop moves it by 1 on each pass, so it never falls below 0. The test `i + 1 < levels.len()`
bounds the sum `i + 1` to at most 3. The proofs know the sum holds `i` plus 1, so the same test bounds `i` to at most
2, and `levels[i]` lies in 0 to 2: each line names both reasons, the loop's move for the low end and the test for the
high one. `levels[i + 1]` computes `i + 1` again from that `i`, so it lies in 1 to 3. Both reads are proven, and so is
every sum in the loop.

An index may also be bounded by its bits, with no test at all. `key & 15` keeps the low 4 bits of a key, and
`key >> 60` its top 4, the sign among them:

```ck 14-proofs-and-bounds/buckets/Main.ck
mod Main

// The level in the slot a key's low 4 bits pick. `& 15` keeps only those bits, so the slot lies in 0 to 15.
fn low(levels: List<Int, size: 16>, key: Int) -> Int = match levels[key & 15] { | Some(v) => v | None => 0 }

// The level in the slot a key's top 4 bits pick. `>> 60` keeps the sign, so they lie in -8 to 7, and 8 more in 0 to 15.
fn top(levels: List<Int, size: 16>, key: Int) -> Int = match levels[(key >> 60) + 8] { | Some(v) => v | None => 0 }

// -31 ends in the bits 0001, so its low bits pick slot 1, which holds 40. Its top 4 bits are all 1, so they read -1
// and pick slot 7, which holds 2.
// returns: 42
fn main() -> Int {
    let levels: List<Int, 16> = [0, 40, 0, 0, 0, 0, 0, 2];
    if low(levels, -31) == 40 && top(levels, -31) == 2 { 42 } else { 0 }
}
```

```output 14-proofs-and-bounds/buckets flow
low 4:62 levels[key & 15] inside 16  proven: the index lies in 0 to 15 by the constant 15
top 7:62 levels[(key >> 60) + 8] inside 16  proven: the index lies in 0 to 15 by the constant 60
top 7:69 (key >> 60) + 8 fits -9223372036854775808 to 9223372036854775807  proven: the value lies in 0 to 15 by the constant 60
top 7:77 60 fits 0 to 63  proven: the value is 60
```

Nothing bounds `key`, and both reads are proven all the same. `key & 15` lies in 0 to 15 for every key, so the line
names the constant 15, the mask its range rests on. `key >> 60` lies in -8 to 7, the values 4 bits hold with their
sign, so `(key >> 60) + 8` lies in 0 to 15, and the line names the constant 60, the amount. The sum fits for the same
reason. The last line is the claim every shift makes, that its amount lies inside the width of `Int`, here 0 to 63.

## Recursion bounds

A function that calls itself carries `rec<N>`, the most levels it may recurse. Without it the compiler refuses the
program, as the first chapter shows. With it, the compiler computes the stack.

A self-call whose answer is the function's answer, with nothing left to do after it, is replaced in place: the
arguments are computed, the parameters overwritten, and the function starts again in the same frame. It is a loop,
and `N` bounds its rounds:

```ck 15-proofs-and-bounds/in-place/Main.ck
mod Main

// The sum of 1 to n, carried in acc. The self-call is the last thing the function does: nothing waits for its answer.
fn rec<100> sum_to(n: Int, acc: Int) -> Int = if n <= 0 { acc } else { sum_to(n - 1, acc + n) }

// 1 + 2 + ... + 8 is 36, and 6 more is 42.
// returns: 42
fn main() -> Int = sum_to(8, 6)
```

```output 15-proofs-and-bounds/in-place binary
stack     111 B   ck_stack_bytes, absolute
in-place/Main.ck:4:86: warning[E0795]: `acc + n` may overflow `i64`, and the program crashes at run time if it does
```

Every other self-call waits for its answer, so each level stacks a frame, and the stack holds `N` of them:

```ck 15-proofs-and-bounds/stacked/Main.ck
mod Main

// The sum of 1 to n. Each level waits for the level below to add n to its answer.
fn rec<100> sum_down(n: Int) -> Int = if n <= 0 { 0 } else { n + sum_down(n - 1) }

// 1 + 2 + ... + 8 is 36, and 6 more is 42.
// returns: 42
fn main() -> Int = sum_down(8) + 6
```

```output 15-proofs-and-bounds/stacked binary
stack     5663 B   ck_stack_bytes, absolute
stacked/Main.ck:4:62: warning[E0795]: `n + sum_down(n - 1)` may overflow `i64`, and the program crashes at run time if it does
```

Both spell the bound the same way, `rec<N>`, and the difference shows in the stack: 111 bytes against 5663. Write the
in-place form when you can.

Each warning is a sum over the recursion's levels, which the proofs do not bound, so the addition keeps its check.

A call past the bound raises the exceeded bound, which crashes the run. A listing cannot pin a crash, so this
compiler test, `too-deep.cktest`, holds the same `sum_down` and a `main` that calls `sum_down(200)`, which asks for
201 levels. The [testing](16-testing.md) chapter explains the format.

```ck 15-proofs-and-bounds/too-deep.cktest
# page: /project.ck
mod Project

const name: String = "too-deep";
const deps: List<String> = [];

# page: /Main.ck
mod Main

// The sum of 1 to n. Each level waits for the level below to add n to its answer.
fn rec<100> sum_down(n: Int) -> Int = if n <= 0 { 0 } else { n + sum_down(n - 1) }

// 200 asks for 201 levels, 200 down to 0, and the bound allows 100.
fn main() -> Int = sum_down(200)

test fn runs() -> Unit {
    let returned: Int = main();
}

# warnings
E0795: 4, 62

# expected:
// The call that would begin level 101 raises the exceeded bound instead, and a raise ends the run with 101.
check clean
crashes: 101
```

```output 15-proofs-and-bounds/too-deep.cktest test
ok    too-deep
tests: 1 passed, 0 failed
```

The test passes because the run crashes with status 101, as its line `crashes: 101` says.

Functions that call each other recurse too. Each function on the cycle carries its own bound, and the compiler names
the cycle of a function that does not:

```ck 15-proofs-and-bounds/cycle/Main.ck
mod Main

// Whether n is even, by walking down to 0 through two functions. Each function on the cycle carries its own bound,
// and odd carries none.
// refuses: E0901: 8, 53
fn rec<10> even(n: Int) -> Bool = if n <= 0 { true } else { odd(n - 1) }

fn odd(n: Int) -> Bool = if n <= 0 { false } else { even(n - 1) }

fn main() -> Int = if even(6) { 42 } else { 0 }
```

```output 15-proofs-and-bounds/cycle check
cycle/Main.ck:8:53: error[E0901]: `odd` lies on the call cycle `odd -> even -> odd` without `rec<N>`; the deepest call chain must be known at compile time, so each function of a recursion needs its bound
```

By Law 4 a bound is exact in both directions: a `rec<N>` on a function that never reaches itself is refused too.

```ck 15-proofs-and-bounds/needless-bound/Main.ck
mod Main

// `twice` calls nothing, so a bound on its recursion claims something the code does not do.
// refuses: E0902: 5, 8
fn rec<4> twice(n: Int) -> Int = n * 2

fn main() -> Int = twice(21)
```

```output 15-proofs-and-bounds/needless-bound check
needless-bound/Main.ck:5:8: error[E0902]: `twice` declares `rec<4>` but no instance of it, the function at the types a call runs it at, ever reaches itself, directly or through other functions; a declared bound must match what the function does
```

## What the proofs do not cover yet

Law 5 asks for a worst-case count of steps for every function, so that every duration is a number the compiler
computes. The compiler does not compute step counts yet: `ckc flow` lists claims, and nothing else.

A proof holds for the program as written, on a machine that executes it faithfully. A run of the program is evidence
of a different kind, and the [testing](16-testing.md) chapter shows how CkLang runs programs to check them.
