# Testing

CkLang has testing at its root. A test is a function of the program, `test fn`, and `ckc test` runs each one as a run
of its own. Past the tests you write, the compiler has its own: a compiler test runs the real program under an
inspector and checks its real memory against what its author wrote down. This chapter shows both.

## test fn

A `test fn` takes nothing and answers `Unit`. It asserts with `Assert::that`, which takes a `Bool`. A test may sit in
any module, beside the code it tests:

```ck 15-testing/ledger/Ledger.ckh
mod Ledger

// The balance after an amount is taken from it. The amount must not pass the balance.
fn withdraw(balance: Int, amount: Int) effect Assert -> Int
```

```ck 15-testing/ledger/Ledger.ck
mod Ledger

// withdraw guards itself: an amount past the balance is a defect in its caller, and the assert crashes the run.
fn withdraw(balance: Int, amount: Int) effect Assert -> Int {
    Assert::that(amount <= balance);
    balance - amount
}

// Taking 8 from 50 leaves 42.
test fn a_withdrawal_lowers_the_balance() -> Unit = Assert::that(withdraw(50, 8) == 42)

// Taking the whole balance leaves nothing.
test fn the_whole_balance_may_go() -> Unit {
    let left: Int = withdraw(42, 42);
    Assert::that(left == 0)
}
```

A test may call `main` and check its answer:

```ck 15-testing/ledger/Main.ck
mod Main

// 50 less 8 is 42.
// returns: 42
fn main() -> Int = Ledger::withdraw(50, 8)

// main answers 42, and the test checks it.
test fn main_answers_42() -> Unit {
    let returned: Int = main();
    Assert::that(returned == 42)
}
```

`ckc test` runs every test of the project and prints one line for each, named by the project and the test:

```output 15-testing/ledger test
ok    ledger::a_withdrawal_lowers_the_balance
ok    ledger::the_whole_balance_may_go
ok    ledger::main_answers_42
tests: 3 passed, 0 failed
```

Each test is a root, as `main` is for `ckc run`: the start of a run of its own, with its own bounded stack. One
program holds many roots. A test fails when its run crashes, for any reason.

Because a test is the start of a run, nothing passes it a value and nothing takes its answer:

```ck 15-testing/test-shapes/Main.ck
mod Main

fn main() -> Int = 0

// A test is the start of a run: nothing passes it a value, and nothing takes its answer.
// refuses: E0861: 8, 9
// refuses: E0861: 10, 9
test fn takes(n: Int) -> Unit = Assert::that(n == 0)

test fn answers() -> Int = 0
```

```output 15-testing/test-shapes check
test-shapes/Main.ck:8:9: error[E0861]: the test `takes` is `(n: Int) -> Unit`, not `() -> Unit`
test-shapes/Main.ck:10:9: error[E0861]: the test `answers` is `() -> Int`, not `() -> Unit`
```

And no call reaches a test:

```ck 15-testing/calls-a-test/Main.ck
mod Main

// No call reaches a test, so the program main starts never holds one.
// refuses: E0862: 6, 5
fn main() -> Int {
    holds();
    0
}

test fn holds() -> Unit = Assert::that(1 == 1)
```

```output 15-testing/calls-a-test check
calls-a-test/Main.ck:6:5: error[E0862]: `holds` is a test, which no call reaches
```

## The Assert effect

`Assert::that` is the one operation of the effect `Assert`, which the stdlib declares. A test has `Assert` in its row
without writing it. Any other function may assert too, and asserting in ordinary code is encouraged: it is how a
program guards itself. Such a function names `Assert` in its row, as `withdraw` does above. Without it the call is
refused:

```ck 15-testing/unguarded/Main.ck
mod Main

// withdraw asserts, but its row does not name Assert.
// refuses: E0413: 6, 5
fn withdraw(balance: Int, amount: Int) -> Int {
    Assert::that(amount <= balance);
    balance - amount
}

fn main() -> Int = withdraw(50, 8)
```

```output 15-testing/unguarded check
unguarded/Main.ck:6:5: error[E0413]: this call uses the effect `Assert`, which the row of `withdraw` does not name
```

A row names the effects whose operations its own body calls. `main` in `ledger` calls `Ledger::withdraw`, not
`Assert::that`, so its row names nothing.

## A failed assert crashes

A failed assert is the one crash a program writes on purpose. It writes on stderr where it stands and the call as the
source writes it, then ends the run with status 101. Nothing traps it: the programmer said the condition must hold,
and it did not.

A `test fn` cannot show this, since a test whose run crashes fails. A compiler test can: it states that its run must
crash. This one, `overdraw.cktest`, holds the same `Ledger` and a `main` that takes 60 from a balance of 50:

```ck 15-testing/overdraw.cktest
# page: /project.ck
mod Project

const name: String = "overdraw";
const deps: List<String> = [];

# page: /Ledger.ckh
mod Ledger

// The balance after an amount is taken from it. The amount must not pass the balance.
fn withdraw(balance: Int, amount: Int) effect Assert -> Int

# page: /Ledger.ck
mod Ledger

// withdraw guards itself: an amount past the balance is a defect in its caller, and the assert crashes the run.
fn withdraw(balance: Int, amount: Int) effect Assert -> Int {
    Assert::that(amount <= balance);
    balance - amount
}

# page: /Main.ck
mod Main

// Taking 60 from a balance of 50 passes it.
fn main() -> Int = Ledger::withdraw(50, 60)

test fn runs() -> Unit {
    let returned: Int = main();
}

# expected:
// 60 is past 50, so the assert in withdraw fails. It writes its place, line 5 and column 5 of Ledger.ck, and the call
// as the source writes it on stderr, and crashes the run with 101. Nothing traps it: main never returns to the test.
check clean
crashes: 101
stderr Ledger.ck:5:5: Assert::that(amount <= balance) failed
```

```output 15-testing/overdraw.cktest test
ok    overdraw
tests: 1 passed, 0 failed
```

The next sections explain the format.

## Mocks

A test's run calls mocks in place of the world. The stdlib's provider of `Console`, `StdioConsole`, holds a mock that
keeps each line in a list, `StdioConsole::mock.lines`, instead of writing it:

```ck 15-testing/greeter/Main.ck
mod Main

// One line that greets a name.
fn greet(name: String) effect Console -> Unit {
    let mut text: String = "Hello, ";
    mut text {
        match text.append(name) {
        | Unit => {}
        | CollectionFull => text = "Hello!"
        }
    }
    Console::line(text)
}

// The run main starts writes on stdout.
// prints: Hello, Ada
// returns: 0
fn main() -> Int {
    greet("Ada");
    0
}

// A test's run keeps each line in the mock instead of writing it.
test fn greet_writes_one_line() -> Unit {
    greet("Ada");
    greet("Grace");
    Assert::that(StdioConsole::mock.lines == ["Hello, Ada", "Hello, Grace"])
}
```

```output 15-testing/greeter test
ok    greeter::greet_writes_one_line
tests: 1 passed, 0 failed
```

The run `main` starts never calls a mock, so `ckc run` writes the line:

```output 15-testing/greeter run
Hello, Ada
```

Only a test reads the mock's state.

## Pinning what a program does

A listing of this book pins what its run does in its `Main.ck`, in comment lines the gate reads:

- `// returns: <Int>`, once: the Int `main` returns. The gate runs the program with `ckc run` and holds its exit
  status to the low 8 bits of that Int.
- `// prints: <line>`, once per line the run writes on stdout, in order. The run must write exactly those lines.

`greeter` above pins `// prints: Hello, Ada` and `// returns: 0`. Derive each pin from the language's rules, never
from a run: a pin copied from the output only proves that the program does what it did.

The canonical programs of `tests/corpus` pin nothing. They are examples, and their tests say what they do.

## Compiler tests

A compiler test is a `.cktest` file: a whole project and what the compiler must do with it, in one file. The
compiler's own suite, `tests/cktest`, holds more than a thousand of them, named by what they show, and
`tests/cktest/README.md` defines the format in full. You will not need one to write a program, but they are the best
place to learn what the compiler delivers.

A line that is exactly one of these headers starts a section:

- `# page: /<path>` holds one file of the project, as `/Main.ck` or `/Ledger.ckh`. `/project.ck` is the project file.
- `# refusals` holds one line per refusal, `<code>: <line>, <column>`. `ckc check` must report exactly these, in this
  order, and no other. A test without the section must check with no refusal.
- `# warnings` holds one line per warning, in the same form, and holds the warnings the same way.
- `# expected:` holds one expectation per line.
- `# stdin` holds the lines the run reads on its standard input, each with its line break, and
  `# stdin, no final line break` the same without the last one. A test without it gives its run no byte.
- `# optimised` compiles the test with the optimisations on, as `ckc build` does. A test runs without them otherwise.

A test whose program runs holds one `test fn`, which calls `main` and the mocks, or holds none and runs the program
`main` starts as a user runs it, with the real providers and its `# stdin` on its standard input. Lines starting with
`//` are comments, where the author derives each expectation. The expectations a reader meets most are:

| Line | Holds when |
|---|---|
| `check clean` | `ckc check` refuses nothing |
| `returns: <n>` | the run reaches main's return, and the Int main returns holds `<n>` in all 64 bits |
| `crashes: <status>` | the run crashes with that status: 101 for a raise or a failed assert |
| `stderr <text>` | the run writes `<text>` on stderr |
| `memory <text>` | the one-line form of each entry `ckc memory` lays out holds `<text>` |
| `frame fn <name> at entry: <local>` | at the first call's entry, the frame holds the local as written |
| `frame fn <name> at return: <local>` | the same, when the first call returns |
| `state <name> (<bytes>) at exit: <parts>` | when the run exits, the state's static object holds the parts |

The README names the rest: `flow`, `hir`, `binary`, `touches` and more.

`ckc test` takes `.cktest` files as it takes projects, and prints one line per test, named by its path without the
extension.

## The memory inspector

A `memory` line checks the compiler's account of itself: the layout `ckc memory` prints, as the one line each entry
takes in a test, where the table reads as rows. A layout bug that loads and stores alike would print the same wrong
layout. A `frame` line checks the machine instead. The test runner runs the binary a user runs, under Linux's `ptrace`,
pauses it, and reads the frame's own bytes. The author writes every offset and every value from the language's rules,
never from what the compiler prints.

```ck 15-testing/inspect.cktest
# page: /project.ck
mod Project

const name: String = "reading";
const deps: List<String> = [];

# page: /Main.ck
mod Main

// A reading of a sensor: whether it is valid, its level and when it was taken.
record Reading { valid: Bool, level: i32, at: Int }

// The level of a valid reading, or 0.
fn level(r: Reading) -> Int = if r.valid { r.level::<Int> } else { 0 }

// A valid reading of level 42.
fn main() -> Int {
    let r: Reading = Reading { valid: true, level: 42, at: 7 };
    level(r)
}

test fn runs() -> Unit {
    let returned: Int = main();
}

# expected:
// A record lays out its fields in source order, each at its own alignment: valid, a Bool of 1 byte, @0; level, an
// i32 aligned to 4, @4 after 3 bytes of padding; at, an Int of 8 bytes aligned to 8, @8. 16 bytes, aligned to 8.
check clean
memory Reading   size 16  align 8   valid Bool @0, level i32 @4, at Int as i64 @8
// main reads r through its address when it passes it, so r lies in main's frame, at its base.
frame fn main at return: r Reading @0 (16) = u8 @0 1, i32 @4 42, i64 @8 7
// The reading is valid, so level answers its level.
returns: 42
```

```output 15-testing/inspect.cktest test
ok    inspect
tests: 1 passed, 0 failed
```

Read the `frame` line: in `main`, when it returns, the local `r`, a `Reading`, lies at offset 0 of the frame and
takes 16 bytes. After the `=` come its parts, each at its offset in the local: a `u8` of 1 at 0, the `true`; an
`i32` of 42 at 4; an `i64` of 7 at 8. Integers are read little-endian at their stored width. Other parts are written
`f32` and `f64` for floats, `bytes @<offset> "<text>"` for a run of bytes, and `bits @<offset> 1101` for a list's
occupancy bits, a `1` for each filled slot.

The 3 bytes of padding at 1 to 3 hold no value, so the line names none. The runner runs the program twice, under two
paints of its stack, and a part whose bytes the two runs read apart is a byte the program never wrote, which fails
the line. A local the compiler put elsewhere, laid out otherwise or wrote with another value fails it too.

A `state` line reads a static object the same way. The state of a mock is one: it lies at an address the binary
fixes, on whole cache lines of 64 bytes. This test, `kept.cktest`, reads the mock of `Console` when the run exits:

```ck 15-testing/kept.cktest
# page: /project.ck
mod Project

const name: String = "kept";
const deps: List<String> = [];

# page: /Main.ck
mod Main

// Two greetings, one line each.
fn main() effect Console -> Int {
    Console::line("Hello, Ada");
    Console::line("Hello, Grace");
    0
}

test fn runs() -> Unit {
    let returned: Int = main();
}

# expected:
check clean
returns: 0
// The test's run calls the mock of StdioConsole, whose state keeps each line in `lines`, a List<String, 16>. Its bits
// take 2 bytes, one bit per slot, and its items follow at 2, each a String: 8 bytes of bits for its 64 bytes, then the
// bytes, 72 in all. "Hello, Ada" is 10 bytes and "Hello, Grace" 12. `input`, the lines a read takes, follows at 1154,
// as long, and `taken`, an Int, at 2312, past 4 bytes that align it to 8. The state lies on whole cache lines of 64
// bytes: 2320 bytes, and 37 lines hold them, 2368.
state StdioConsole::mock (2368) at exit: bits @0 11, bits @2 1111111111, bytes @10 "Hello, Ada", bits @74 111111111111, bytes @82 "Hello, Grace"
```

```output 15-testing/kept.cktest test
ok    kept
tests: 1 passed, 0 failed
```

`bits @0 11` says the first two slots of `lines` are filled and the other fourteen are empty: every bit past the ones
written must be clear. Each line is then a `String`, a list of bytes: its own bits, then its bytes.

The compiler is the guide, but it does not grade its own homework. Every number in these tests comes from the rules
of [memory](13-memory.md), and the machine says whether the program really holds them.
