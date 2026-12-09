# Effects

An effect is anything a function does to the world outside its own values: it reads a sensor, writes a line, checks an
assertion. CkLang names each one. An `effect` declaration is the contract, a module that `provides` it is the
implementation, and every function that calls an operation of the effect names it in its row. The compiler wires each
call to one provider when it builds the program, so an effect costs exactly what a plain call costs.

This chapter declares an effect, provides it twice, chooses between the providers, mocks one for tests, and then shows
the two effects every program already has: `Console` and `Assert`.

## Declaring an effect

An effect declaration names the effect and lists its operations, each by its signature alone. Here is a thermometer
with several channels, declared in the header `Sensors.ckh`:

```ck 11-effects/sensor/Sensors.ckh
mod Sensors

// A thermometer with several channels. `read` answers the temperature on one channel, in whole degrees.
effect Sensor {
    fn read(channel: Int) -> Int
}
```

The declaration holds no body. It says what a caller may ask, not how the answer is made. `Sensors` is a module of a
header alone: nothing in it needs a body.

## The row

A function that calls an operation names the effect in its row, after `effect` and before the result:

```ck 11-effects/sensor/Main.ck#warm
// Whether channel 1 reads at least 20 degrees. The body calls an operation of Sensor, so the row names it.
fn warm() effect Sensor -> Bool = Sensor::read(1) >= 20
```

A call of an operation is written `Effect::operation(...)`, as `Sensor::read(1)`. A row lists several effects with
commas, as `effect Supervisor, Console`.

The row names exactly the effects whose operations the function's own body calls. A caller of `warm` calls no
operation itself, so its row stays empty:

```ck 11-effects/sensor/Main.ck#main
// The bench reads 21 degrees, which is warm: main answers 1. main calls no operation itself, so it has no row.
// returns: 1
fn main() -> Int {
    if warm() {
        1
    } else {
        0
    }
}
```

A caller that restates its callee's effect declares more than it does, which Law 4 refuses:

```ck 11-effects/restated/Main.ck#report
// report calls warm, not an operation of Sensor: its row names an effect its own body never uses.
// refuses: E0509: 8, 20
fn report() effect Sensor -> Int {
    if warm() {
        1
    } else {
        0
    }
}
```

```output 11-effects/restated check
restated/Main.ck:8:20: error[E0509]: `report` names the effect `Sensor`, but its body calls none of its operations
```

A body that calls an operation its row does not name is refused too, with E0413. The chapter [Why CkLang](01-why.md)
shows both directions with `Console`.

## Providers

A provider is a module that implements an effect. Its header line says which one, `mod Bench provides Sensor`, and it
holds one function for each operation, with the operation's name and signature:

```ck 11-effects/sensor/Bench.ck#read
// The thermometer on the test bench reads 21 degrees on every channel.
fn read(channel: Int) -> Int = 21
```

Its header, `Bench.ckh`, is the line `mod Bench provides Sensor` alone: no other module calls `Bench::read` by name.
Every call of `Sensor::read` reaches it. `main` above answers 1, since 21 is warm.

A provider's function takes and answers exactly the operation's types. One that takes an `i8` where the operation
takes an `Int` is refused at the function:

```ck 11-effects/mismatch/Bench.ck#read
// The operation takes the channel as an Int, and this function takes an i8.
fn read(channel: i8) -> Int = 21
```

```output 11-effects/mismatch check
mismatch/Bench.ck:5:4: error[E0965]: `Bench::read` is `(i8) -> Int as i64`, but the operation `Sensor::read` is `(Int as i64) -> Int as i64`
```

A call needs exactly one provider to answer it. With none, the call is refused:

```output 11-effects/unprovided check
unprovided/Main.ck:5:34: error[E0503]: the effect `Sensor` has no provider
```

With two, the compiler does not pick one. Here `Field` provides `Sensor` beside `Bench`:

```ck 11-effects/undecided/Field.ck
mod Field provides Sensor

// The thermometer out in the field reads 4 degrees on every channel.
fn read(channel: Int) -> Int = 4
```

```output 11-effects/undecided check
undecided/Main.ck:5:34: error[E0504]: the effect `Sensor` has 2 providers, `Bench`, `Field`, and config.dev.ck chooses none
```

## Choosing a provider: config.dev.ck

The config file of an environment chooses the providers. It sits beside `project.ck`, it is named
`config.<environment>.ck`, and it is no module: it holds one value, `config { ... }`. Its `effects` list names a
provider for each effect it chooses:

```ck 11-effects/chosen/config.dev.ck
config {
    effects: [ Sensor { provider: Field } ]
}
```

```ck 11-effects/chosen/Main.ck
mod Main

// The config chooses Field, which reads 4 degrees, where Bench would read 21.
// returns: 4
fn main() effect Sensor -> Int = Sensor::read(1)

// The config chooses the provider, and a test's run calls that provider's mock. Field has none, so the test's run
// calls Field's own `read`. Bench's mock, which would read 15, is not the one chosen.
test fn the_field_reads_four() -> Unit = Assert::that(main() == 4)
```

The same source with another config file is another program: a simulator, a test bench, the flight hardware. Today
`ckc` builds every program in the environment `dev`, so it reads `config.dev.ck`, and no flag chooses another file
yet. A config of another environment beside the code is not read:

```ck 11-effects/elsewhere/config.prod.ck
config {
    effects: [ Sensor { provider: Field } ]
}
```

```output 11-effects/elsewhere check
elsewhere/Main.ck:5:34: error[E0504]: the effect `Sensor` has 2 providers, `Bench`, `Field`, and config.dev.ck chooses none
```

The `actors` list of the same file is the subject of the chapter [Actors](12-actors.md).

## Mocks

A provider carries its own mock, in the same file, in a `mock` block. The mock holds its state as `let mut` fields and
answers the operations with functions of their signatures:

```ck 11-effects/sensor/Bench.ck#mock
// A test's run calls this mock in place of `read` below. It reads 15 degrees and keeps each channel it was asked for,
// the first four.
mock {
    let mut channels: List<Int, 4> = [];

    fn read(channel: Int) -> Int {
        match channels.append([channel]) {
        | Unit => {}
        | CollectionFull => {}
        }
        15
    }
}
```

A test's run calls the mock wherever the program calls the operation, through any number of functions. The run `main`
starts never does. After the code under test, the test reads the mock's state through the provider, as
`Bench::mock.channels`:

```ck 11-effects/sensor/Main.ck#test
// The test's run calls the mock, which reads 15 degrees: not warm. The mock kept the one channel it was asked for.
test fn the_mock_reads_cold() -> Unit {
    Assert::that(!warm());
    Assert::that(Bench::mock.channels == [1])
}

// A test is a run of its own, so it starts the mock's state at its fields' values: whichever of the two tests runs
// second finds no channel kept by the first.
test fn each_test_starts_the_mock_afresh() -> Unit {
    Assert::that(warm() == false);
    Assert::that(Bench::mock.channels == [1])
}
```

```output 11-effects/sensor test
ok    sensor::the_mock_reads_cold
ok    sensor::each_test_starts_the_mock_afresh
tests: 2 passed, 0 failed
```

Each test is a run of its own, so each starts the mock's state at its fields' values. The mock lives beside the code
it stands in for, so the two change together.

A mock answers every operation of its effect. One that leaves an operation out is refused:

```ck 11-effects/partial/Bench.ck#mock
// The mock answers `read` but not `calibrate`.
mock {
    fn read(channel: Int) -> Int = 15
}
```

```output 11-effects/partial check
partial/Bench.ck:5:1: error[E0513]: the mock of `Bench` answers no `calibrate`, an operation of `Sensor`
```

A mock's state exists only in a test's run, so only a test reads it:

```ck 11-effects/peek/Main.ck
mod Main

// main reads the mock's state, which exists only in a test's run.
// refuses: E0517: 6, 11
fn main() -> Int {
    match Bench::mock.channels[0] {
    | Some(channel) => channel
    | None => 0
    }
}
```

```output 11-effects/peek check
peek/Main.ck:6:11: error[E0517]: `Bench::mock.channels` reads the state of a mock, which only a test's run holds
```

A provider without a mock, such as `Field` above, answers a test's run with its own functions.

## Zero cost

The compiler resolves each operation to its provider's function when it builds the program. A program that reads the
sensor once:

```ck 11-effects/direct/Main.ck
mod Main

// The bench reads 21 degrees on channel 1.
// returns: 21
fn main() effect Sensor -> Int = Sensor::read(1)
```

`ckc memory` prints its memory. The lines before the two functions are the stdlib's types. The last line is the
deepest chain of calls, and it runs from `main` straight to `Bench::read`, with nothing between the two:

```output 11-effects/direct memory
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
fn Bench::read  size 0  align 1   Bench::read_channel Int as i64 in register
stack     71 B   entry 16, fn main 16, fn Bench::read 16, crt 23
```

A mock's state is a block like any record, laid out by the compiler:

```output 11-effects/sensor memory Bench::mock
Bench::mock  size 40  align 8   channels.bits @0 (1), channels.items @8 (4 x 8)
```

## Console: printing is an effect

A program writes on stdout through the effect `Console`, which the stdlib's `Terminal.ck` declares with one
operation, `line`. It writes its text and a line break. Its provider is the stdlib's `StdioConsole`, and no config
names it:

```ck 11-effects/printing/Main.ck#countdown
// Writes the count from three down to one, then the lift-off.
fn countdown() effect Console -> Unit {
    Console::line("3");
    Console::line("2");
    Console::line("1");
    Console::line("Lift-off!")
}

// Writes that the countdowns are done.
fn done() effect Console -> Unit = Console::line("Done.")
```

```output 11-effects/printing run
3
2
1
Lift-off!
```

`StdioConsole` carries a mock like any provider. It keeps each line in `lines`, a list of 16 strings, so a test reads
what the code wrote. A line past the sixteenth is not kept:

```ck 11-effects/printing/Main.ck#test
// The mock keeps each line the run writes, in order.
test fn the_count_ends_in_lift_off() -> Unit {
    countdown();
    Assert::that(StdioConsole::mock.lines == ["3", "2", "1", "Lift-off!"])
}

// The mock keeps the first 16 lines: the four countdowns write 16, and the seventeenth line is not kept.
test fn the_mock_keeps_sixteen_lines() -> Unit {
    countdown();
    countdown();
    countdown();
    countdown();
    done();
    Assert::that(StdioConsole::mock.lines == [
        "3", "2", "1", "Lift-off!",
        "3", "2", "1", "Lift-off!",
        "3", "2", "1", "Lift-off!",
        "3", "2", "1", "Lift-off!"
    ])
}
```

## Assert: guarding is an effect

`Assert::that(condition)` holds a condition. It is an operation of the effect `Assert`, which the stdlib's
`Assertions.ck` declares and its `Crash.ck` provides. Asserting in ordinary code is allowed and encouraged, and the row
says so:

```ck 11-effects/guard/Main.ck#withdraw
// What is left of a balance after a withdrawal. The withdrawal never takes more than the balance holds: withdraw
// asserts it, so its row names Assert.
fn withdraw(balance: Int, amount: Int) effect Assert -> Int {
    Assert::that(amount <= balance);
    balance - amount
}
```

`withdraw(80, 50)` answers 30. A `test fn` has `Assert` in its row without writing it. Any other function that asserts
names it:

```ck 11-effects/unguarded/Main.ck
mod Main

// withdraw asserts, but its row does not name Assert.
// refuses: E0413: 6, 5
fn withdraw(balance: Int, amount: Int) -> Int {
    Assert::that(amount <= balance);
    balance - amount
}

fn main() -> Int = withdraw(80, 50)
```

```output 11-effects/unguarded check
unguarded/Main.ck:6:5: error[E0413]: this call uses the effect `Assert`, which the row of `withdraw` does not name
```

A condition that fails crashes the program on purpose, and nothing traps it. The run exits with 101:

```ck 11-effects/crashing/Main.ck#main
// 90 is past 80, so the assert fails and crashes the run, which exits with 101.
// main never answers.
// returns: 101
fn main() -> Int = withdraw(80, 90)
```

Its `// returns: 101` pin holds the exit status of the crash, since `main` never returns.

The next chapter builds on effects: an actor sends, stops and waits through the effect `Supervisor`.
