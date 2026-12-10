# The standard library

The stdlib is CkLang written in CkLang. The compiler knows no `+`, no `List` and no `Console` of its own: each is a
declaration in a file of the stdlib's directory, which every `ckc` command reads, as
[Modules and headers](11-modules-and-headers.md) says. A program uses all of it without naming a module.

This chapter walks the stdlib module by module: what each declares, and where the book shows it at work. The files
are in `tests/stdlib` of the compiler's repository, and each opens with a comment that says what it holds.

| Module | File | What it holds |
|---|---|---|
| `Floor` | `Floor.ckh` | The machine's types, `i8` to `u64`, `f32`, `f64`, `Bool`, `bit`, `byte`, `Char`, and the leaves |
| `Types` | `Types.ck` | `Int`, `Size`, `String`, `List`, `Option`, `Decimal`, `Collection`, `Error` and the stdlib's errors |
| `Prelude` | `Prelude.ck` | The operator traits and their impls, `Show`, `Cut`, `Widen`, `Literal`, rounding and `sqrt` |
| `Operators` | `Operators.ck` | Every operator: its symbol, its precedence and the trait it calls |
| `Currencies` | `Currencies.ck` | `Money`, its currencies, its literals and `Rate` |
| `Rings` | `Rings.ck` | `Ring`, a queue of a fixed number of slots |
| `Terminal`, `StdioConsole` | `Terminal.ck`, `StdioConsole.ck` | The effect `Console` and its provider, with a mock |
| `Assertions`, `Crash` | `Assertions.ck`, `Crash.ck` | The effect `Assert` and its provider |
| `Time`, `MonotonicClock` | `Time.ck`, `MonotonicClock.ck` | The effect `Clock` and its provider, with a mock |
| `Files`, `Directories`, `LinuxDisk` | `Files.ckh`, `Directories.ckh`, `LinuxDisk.ckh`, `LinuxDisk.ck` | The effects `File` and `Directory`, their errors, and their one provider |
| `Actors`, `Mailboxes`, `RoundRobin` | `Actors.ck`, `Mailboxes.ck`, `RoundRobin.ck` | What an actor becomes, its mail, and the `Supervisor` |
| `Http`, `PipeTransport` | `Http.ck`, `PipeTransport.ck` | A request and its response, the effect `Transport` and its provider, with a mock |

## Floor: the machine

`Floor.ckh` is a header, and the one unit with no CkLang body: its leaves are what the compiler delivers itself. It
declares each machine type by its width, its sign and whether it is a float, so `i32` is
`newtype i32 { size: 32, signed: true, float: false }`, and each leaf the stdlib's bodies end in: an integer addition
`Floor::iadd`, a float's square root `Floor::fsqrt`. A leaf of the kernel is one of Linux's syscalls, numbered after
its name as Linux on x86-64 numbers it, `fn write { syscall: 1 } (d: Descriptor, bytes: List<byte, size: n>) -> Int or
Errno`: it passes its values to the kernel and the kernel's answer back, the result or the error number, which the
provider above it matches. The compiler knows no syscall by name: it makes the one the leaf numbers, and it computes
every count and size it passes, a list's slots from the list and a path's 0 byte from its `KernelPath`. Everything
above the Floor is ordinary CkLang that reaches down to it, so a program reads the whole path from `a + b` to the
instruction, and from `File::read` or a web actor's transport to the syscalls, in the stdlib's own files.

## Types: the shapes every program uses

`Types.ck` names the types the other chapters use from the first page on:

- `Int` is `i64`, and `Size` is `u16`, the type of every capacity.
- `List<T, size: n>`, the one sequence, and `String<size: n>`, an alias of a list of bytes, with `String` alone a
  `String<size: 64>`. [Lists and strings](09-lists-and-strings.md) shows both.
- `Collection`, the trait of every list: its `size`, `len()`, `pos()` and `clear()`.
- `Option<T>`, `Some` or `None`, which a read of a slot answers.
- `Decimal<places: p>`, the exact fractional number, which [Values and types](05-values-and-types.md) shows.
- `Error`, the trait of an error, whose one method `hint` answers the text a person reads about what went wrong. A
  function answers an error in a union, `T or E`, which its caller matches, as
  [Data and unions](08-data-and-unions.md) shows with `CollectionFull`, what an `append` that does not fit answers.

The last of them is `IntegerBound`, the error an integer's arithmetic meets: `Overflow`, `ShiftPastWidth` or
`DivideByZero`. `T::checked(e)` answers `T or IntegerBound`, the value of `e`, or the bound of the claim of its
arithmetic that failed, and nothing crashes:

```ck 20-standard-library/bounds/Main.ck#checked
// `Int::checked(e)` answers e, or the IntegerBound of the claim of its arithmetic that failed: a divisor of 0 is
// DivideByZero.
fn share(total: Int, people: Int) -> Int or IntegerBound = Int::checked(total / people)

// Writes the share, or the hint of the bound that failed.
fn tell(total: Int, people: Int) effect Console -> Unit {
    match share(total, people) {
    | n: Int => Console::line(n.show())
    | e: IntegerBound => Console::line(e.hint())
    }
}
```

`T::wrap(e)` and `T::clamp(e)` answer a plain `T` instead: a claim that fails is cut back into the type, modulo its
width by `wrap`, to its least or greatest value by `clamp`:

```ck 20-standard-library/bounds/Main.ck#cut
// 200 + 100 is past the u8's 255. `wrap` cuts it modulo 256, to 44; `clamp` cuts it to the side it passed, 255.
fn wrapped(a: u8, b: u8) -> u8 = u8::wrap(a + b)

fn clamped(a: u8, b: u8) -> u8 = u8::clamp(a + b)
```

```output 20-standard-library/bounds run
3
the divisor is 0
```

## Prelude: what the operators call

`Prelude.ck` declares a trait for each operator, `Add`, `Sub`, `Mul`, `Div`, `Rem`, `Neg`, `Equals`, `Ord`, the bit
operators and the shifts, and an impl of each at every machine type it fits, whose body is one Floor leaf. A program
adds its own impls beside them, as [Traits and generics](10-traits-and-generics.md) does for an `Amount`. The Prelude
also holds:

- `Show`, a value as a `String`, at an `Int` and at a string: `n.show()`.
- `Equals` at every list whose element has it, so two lists compare slot by slot.
- `Concat`, the `++` of two lists, and `Append`, `xs.append(ys)` into the free slots of `xs`.
- `Cut`, `xs.cut<n>()`, the first `n` slots of a list.
- `Rounding` and `SquareRoot`: `x.round()`, `x.truncate()`, `x.floor()`, `x.ceil()` and `x.sqrt()` of a float.
- `Widen`, how `x::<T>` keeps a value in a wider instance of its type, as a `Decimal<1>` in a `Decimal<3>`.
- `Literal`, how a type claims its literals, as `12%` a `Percent`.
- `Decimal`'s operators, over the `i64` of its units.

[Values and types](05-values-and-types.md) and [Lists and strings](09-lists-and-strings.md) show each at work.

## Operators: the precedence ladder

`Operators.ck` declares every operator: its symbol, its precedence and the trait it calls. The compiler holds no table
of its own, so this file is the language's table:

| Precedence | Operators | Trait |
|---|---|---|
| 11 | prefix `-`, `~`, `!` | `Neg`, `BitNot`, `Not` |
| 10 | `*`, `/`, `rem` | `Mul`, `Div`, `Rem` |
| 9 | `+`, `-` | `Add`, `Sub` |
| 8 | `++` | `Concat` |
| 7 | `<<`, `>>` | `Shl`, `Shr` |
| 6 | `<`, `<=`, `>`, `>=` | `Ord` |
| 5 | `==`, `!=` | `Equals` |
| 4 | `&` | `BitAnd` |
| 3 | `^` | `BitXor` |
| 2 | `\|` | `BitOr` |
| 1 | `&&` | none: it is an `if` |
| 0 | `\|\|` | none: it is an `if` |

The higher binds tighter, and a chain of one precedence groups left to right, as it is written:

```ck 20-standard-library/operators/Main.ck#chains
// `*` stands higher on the ladder than `+`, so 2 + 3 * 4 is 2 + 12, 14.
fn ladder() -> Int = 2 + 3 * 4

// One precedence groups left to right, as written: 10 - 4 + 2 is (10 - 4) + 2, 8, and never 10 - (4 + 2).
fn chain() -> Int = 10 - 4 + 2
```

The compiler never regroups a chain, since `(a + b) + c` may overflow where `a + (b + c)` does not, and the proofs of
[Proofs and bounds](15-proofs-and-bounds.md) read the grouping written.

## Currencies: money

`Currencies.ck` declares `Money<currency: c, places: p>`, an exact amount in one currency, the currencies `USD` and
`EUR`, the literals `$12.99` and `EUR23.44`, and `Rate`, through which `m.convert(rate)` crosses from one currency to
another. Two currencies are two types, so `$12 + EUR5` is no sum, and the stdlib knows no rate: a program writes each
one it knows. [Values and types](05-values-and-types.md) shows money in its section on marked literals.

## Rings: a queue

`Rings.ck` declares `Ring<T, size: n>`, a queue of `n` slots, read in the order it was written, and the trait `Queue`
it answers to. `write` puts an item behind the others, `read` takes the first, and `count()` is the items written and
not read yet. A ring never grows: a write to a full one writes nothing and answers `RingFull`, which the caller
handles as it handles `CollectionFull`.

```ck 20-standard-library/ring/Main.ck#ring
// Writes an item behind the others: 0 when it went in, or the slots of the ring when every one holds an item not read
// yet.
fn put(mut ring: Ring<Int, size: 3>, item: Int) -> Int {
    match ring.write(item) {
    | Unit => 0
    | full: RingFull => full.size
    }
}

// Takes the item written first, or 0 when the ring is empty.
fn take(mut ring: Ring<Int, size: 3>) -> Int {
    match ring.read() {
    | Some(item) => item
    | None => 0
    }
}
```

A ring starts empty, both of its heads at slot 0. Each head goes round, so after the last slot comes slot 0 again:

```ck 20-standard-library/ring/Main.ck#main
// 1, 2 and 3 fill the three slots, and 4 finds the ring full: 3. The read takes 1, the item written first, and frees
// slot 0, so 5 goes round into it. The ring holds 3 items, and the reads take 2, 3 and 5 in the order they were
// written, then find it empty: 0.
// prints: 0
// prints: 0
// prints: 0
// prints: 3
// prints: 1
// prints: 0
// prints: 3
// prints: 2
// prints: 3
// prints: 5
// prints: 0
// returns: 0
fn main() effect Console -> Int {
    let mut ring: Ring<Int, size: 3> = Ring { slots: [], write: 0, read: 0 };
    let one: Int = put(ring, 1);
    Console::line(one.show());
    let two: Int = put(ring, 2);
    Console::line(two.show());
    let three: Int = put(ring, 3);
    Console::line(three.show());
    let four: Int = put(ring, 4);
    Console::line(four.show());
    let first: Int = take(ring);
    Console::line(first.show());
    let five: Int = put(ring, 5);
    Console::line(five.show());
    Console::line(ring.count().show());
    let second: Int = take(ring);
    Console::line(second.show());
    let third: Int = take(ring);
    Console::line(third.show());
    let fourth: Int = take(ring);
    Console::line(fourth.show());
    let none: Int = take(ring);
    Console::line(none.show());
    0
}
```

An actor's mail is the stdlib's other queue, below.

## The effects every program has

Six effects are declared in the stdlib, each with its provider, so a program has them with no config:

| Effect | Declared in | Operations | Provider | Mock |
|---|---|---|---|---|
| `Console` | `Terminal` | `line(text)` | `StdioConsole` | `StdioConsole::mock.lines` |
| `Assert` | `Assertions` | `that(condition)` | `Crash` | none |
| `Clock` | `Time` | `now()`, `sleepUntil(at)` | `MonotonicClock` | `MonotonicClock::mock.time`, `.sleeps` |
| `File` | `Files` | `read(path, into)`, `write(path, bytes)`, `append(path, bytes)`, `size(path)`, `remove(path)` | `LinuxDisk` | `LinuxDisk::mock.seedFile`, `.seedDirectory`, `.refuse` |
| `Directory` | `Directories` | `entries(path, into)`, `make(path)`, `remove(path)` | `LinuxDisk` | the same disk |
| `Supervisor` | `Actors` | `start`, `stop`, `restart`, `send`, `ask`, ... | `RoundRobin` | `RoundRobin::mock.delivered`, `.undelivered` |
| `Transport` | `Http` | `descriptor()`, `take()`, `answer(response)` | `PipeTransport` | no state |

[Effects](12-effects.md) shows `Console` and `Assert`, and [Actors](13-actors.md) the `Supervisor` and the
`Transport` of a web actor.

`File` works on the whole file a path names, a `String`, so no handle stays open between two calls. Each operation
answers its errors in a union: `NotFound` when nothing is at the path, or no directory to make the file in, `NoAccess`
when the kernel refuses the program, and for `read` `FileTooLarge` when the file holds more bytes than `into` has slots.
Any other failure, as a full disk, is the machine failing under the program, and crashes it.

`Directory` works the same way on directories. `entries(path, into)` writes the name of each entry but `.` and `..`
into a slot of `into`, a list of strings, and answers how many it wrote; it answers `TooMany` when they outnumber the
slots, and `NameTooLong` when a name does not fit a slot's string, and then writes nothing. `make` answers `Exists` when
something is at the path, and `remove` answers `NotEmpty` for a directory that holds entries. `LinuxDisk` provides both
effects, so it names each operation it answers, as `fn File::remove` and `fn Directory::remove`.

A test's run answers both effects from `LinuxDisk`'s mock, one disk in memory that `File` and `Directory` both see. It
starts empty, and the test sets it up before it calls the code under test: `LinuxDisk::mock.seedFile(path, bytes)`
puts a file on it, `.seedDirectory(path)` a directory, and `.refuse(path)` has every operation on the path answer
`NoAccess`. It holds 16 files of at most 256 bytes, 16 directories and 16 refused paths, and a write or a make past
them crashes the run, as a full disk does.

`Clock` reads the time as the nanoseconds of the machine's monotonic clock, an `Int`, which counts on from a point
fixed at boot and never steps back. `Clock::sleepUntil(at)` returns once the time is `at`, and at once when it is past
already, so a program that wakes late catches up instead of drifting:

```ck 20-standard-library/clock/Main.ck#nap
// Sleeps until `pause` nanoseconds past now, and answers the time it woke at. A time past the Int is clamped to its
// greatest value.
fn nap(pause: Int) effect Clock -> Int {
    let start: Int = Clock::now();
    Clock::sleepUntil(Int::clamp(start + pause));
    Clock::now()
}
```

A test's run calls the clock's mock, which never sleeps. Its time starts at 0, and a sleep moves it on to the deadline
and counts itself, so a test of a program that waits runs at once and reads where the time went:

```ck 20-standard-library/clock/Main.ck#test
// The mock never sleeps: its time starts at 0, and a sleep moves it on to the deadline and counts itself.
test fn a_nap_moves_the_mock_on() -> Unit {
    let woke: Int = nap(20);
    Assert::that(woke == 20);
    Assert::that(MonotonicClock::mock.time == 20 && MonotonicClock::mock.sleeps == 1)
}

// A deadline already past leaves the time where it is, since the clock never steps back, and still counts a sleep.
test fn a_deadline_past_keeps_the_time() -> Unit {
    let first: Int = nap(20);
    let second: Int = nap(-5);
    Assert::that(first == 20 && second == 20);
    Assert::that(MonotonicClock::mock.sleeps == 2)
}
```

The Metronome of [Actors](13-actors.md) ticks an actor on this clock.

## Actors, Mailboxes and RoundRobin: what an actor becomes

An `actor` is no machinery of the compiler's own. `Actors.ck` declares what an actor becomes: the record of its state,
the trait `Actor` of what the Supervisor does to it, `Inbox` and `Answered` for its mail, `Roster`, through which the
config's list of actors is started and served, and the effect `Supervisor`. `Mailboxes.ck` declares where an actor's
calls wait, the trait `Mailbox` and its two impls, `OrderedMailbox`, the one an actor gets when its config names
none, and `UnorderedMailbox`. `RoundRobin.ck` provides the `Supervisor`: it starts every listed actor, then serves
them round after round, each round giving every actor one turn in the order the config lists them, until none runs.

The mailbox is the seam between the Supervisor and an actor. Every message goes through the Supervisor, which calls the
mailbox for the message's type. The mailbox copies the message into a free slot and answers the ticket of its call, or
answers that it is full, and then the Supervisor crashes the actor. The mailbox owns its slots, and the Supervisor owns
what happens to the actor. A message to a stopped actor is not delivered either.

The Supervisor's operations name the actor A after their name:

| Operation | What it does |
|---|---|
| `start()` | Starts every listed actor and serves them round after round until none runs. |
| `stop<A>()`, `restart<A>()` | Stops A, or puts its fields back to their declared values. |
| `send<A>(message)` | Delivers the message, and lets go of its call at once. |
| `ask<A>(message)` | Delivers the message, and answers `Some` ticket of its call, or `None` when it was not delivered. |
| `waits<A>(ticket)` | Whether the call the ticket names is still to end. |
| `takeAnswer<A, M, R>(ticket)` | The call's answer, `None` when it was flushed, and frees its slot. |
| `release<A>(ticket)` | Lets go of the call, which frees its slot once it ends. |

A program writes `send` and `await` a `send`; the compiler turns an awaited send into `ask`, waits on its ticket and
takes its answer. An await whose message was not delivered has no ticket to wait on, so its call ends flushed at once.
The operations that take a ticket only ever see the ticket of a delivered message.

A test's run calls the mock `RoundRobin` carries. It delivers every message as the Supervisor does and counts each one
it delivered in `delivered` and each one it did not in `undelivered`, which [Actors](13-actors.md) reads in a test of
a full mailbox.

So the rules of [Actors](13-actors.md), the order an actor's calls start in, what a full mailbox does and how a
crashed actor restarts, are CkLang a program can read in these three files.
