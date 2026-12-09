# Why CkLang

CkLang is a language for programs that must not surprise anyone: the flight computer of a satellite, the control loop
of an aircraft, the core of a bank's ledger, a trading engine, a game engine, a machine learning library. In these
programs a pause, an allocation that fails, a stack that overflows or an effect nobody declared is a failure in the
field. CkLang moves each of those questions to the compiler, which answers it before the program runs.

A few minutes to start, a lifetime to master.

## The Five Laws

Five laws decide what CkLang is. Every feature follows from them.

1. **Every size, offset, capacity and location is a number the compiler computes from source.** There is no
   allocation, no growth, no handle and no reflection.
2. **One name, one meaning, nothing special.** No type gets a rule of its own, no keyword changes meaning with its
   context, and no diagnostic carries two facts.
3. **Only the machine speaks truth.** A claim about behavior exists as a program that runs, or it does not exist. This
   book follows the law: every program in it is a listing the build runs.
4. **Exactness, both directions, everywhere.** What a program declares is exactly what it does: types, sizes, frames,
   effects. Declaring too much is as wrong as declaring too little.
5. **Every duration is a number the compiler computes from source.** Each function carries a worst-case count of
   steps, summed over its bounded calls. A profile, a benchmark or a deadline checked at run time is never the proof.

## The four pillars

The language stands on four ideas. This chapter shows each with a listing where the compiler delivers it today; the
later chapters show the rest as the compiler grows.

### Plex memory

A value is a plex: a block of memory whose size and layout the compiler knows, laid out at offsets it computes.
Without a good reason there is no memory management at all. A list has a capacity written in its type:

```ck 01-why/sizes/Main.ck
mod Main

// The last four altitudes a probe measured, and how many of them it has measured so far.
record Track { altitudes: List<i32, size: 4>, measured: Int }

const empty: Track = Track { altitudes: [], measured: 0 };

// No altitude is measured yet.
// returns: 0
fn main() -> Int = empty.measured
```

`ckc memory` prints the layout the compiler computed. The four slots of `i32` take 4 bytes each, after the bits that
mark which slots are filled, and `measured` follows at offset 24. A `Track` is 32 bytes, wherever it lives:

```output 01-why/sizes memory Track
Track     32 bytes, align 8

  @0   altitudes  List<i32, size: 4>    20
  @0     bits     occupancy              1
  @1     ·        padding                3
  @4     items    i32 x 4               16
  @20  ·          padding                4
  @24  measured   Int as i64             8
```

Recursion is bounded the same way. A function that calls itself names the deepest chain of calls it may make, so the
compiler can compute the stack:

```ck 01-why/bounded/Main.ck#settle
fn rec<16> settle(n: Int) -> Int = if n <= 0 { 0 } else { settle(n - 1) }
```

Without the bound, the compiler refuses the program:

```ck 01-why/endless/Main.ck#count
fn count(n: Int) -> Int = if n <= 0 { 0 } else { 1 + count(n - 1) }
```

```output 01-why/endless check
endless/Main.ck:6:54: error[E0901]: `count` calls itself without `rec<N>`; the deepest call chain must be known at compile time, so a recursion needs its bound
```

So the whole stack a program needs is a number in the binary:

```output 01-why/bounded binary
stack     95 B   ck_stack_bytes, absolute
```

### Effects, injected

Anything a function does to the world, such as writing a line, is an effect, and the function's signature names it in
its row, after `effect`:

```ck 01-why/injected/Main.ck#greet
fn greet(name: String) effect Console -> Unit = Console::line(name)
```

A function that writes without saying so is refused:

```ck 01-why/silent/Main.ck#greet
fn greet() -> Unit = Console::line("Hello")
```

```output 01-why/silent check
silent/Main.ck:6:22: error[E0413]: this call uses the effect `Console`, which the row of `greet` does not name
```

And by Law 4, so is a row that names an effect its body never calls:

```ck 01-why/loud/Main.ck#main
fn main() effect Console -> Int = 0
```

```output 01-why/loud check
loud/Main.ck:6:18: error[E0509]: `main` names the effect `Console`, but its body calls none of its operations
```

An effect is an interface, and a module provides it: the stdlib's `StdioConsole` provides `Console`. The run `main`
starts calls the provider, which writes `Ada` on stdout. A test's run calls the provider's mock instead, which keeps
each line rather than writing it:

```ck 01-why/injected/Main.ck#test
// A test's run calls the mock of Console's provider, which keeps each line instead of writing it.
test fn greet_writes_the_name() -> Unit {
    greet("Ada");
    Assert::that(StdioConsole::mock.lines == ["Ada"])
}
```

The design goes further: each environment, a test, a simulator, the flight hardware, configures its own providers,
wired when the program is built.

### Bounded serial actors

In the design, all true work runs in actors. An actor has a bounded mailbox and handles its messages one at a time,
so no two pieces of work share memory at once. To do more in parallel, a program starts more actors. When a mailbox
overflows, the program crashes on purpose: a bound that was wrong is a defect, not a condition to recover from. The
chapter on actors shows what the compiler delivers of this today.

### Two phases

In the design, a program runs in two phases. The first learns the hard sizes the second needs, such as the size of a
file. The second runs the bounded application with those sizes fixed. No chapter of this book shows it yet.

## What CkLang refuses

CkLang is built to refuse whatever would make a size, a duration or an effect unknown before the program runs. The
listings above show three such refusals: a recursion without a bound, an effect a signature hides and an effect a
signature names in vain. Each is a compile error with a code, never a check at run time. What remains is a language
the compiler can prove things about, and a program whose memory you can read off a page.

## Who it is for

Programmers who build systems where determinism is a must, and who would rather argue with a compiler today than with
a crash in the field tomorrow.
