# Compiler tests

A `.cktest` file is one compiler test: a small project and what the compiler
must do with it. `scripts/test.sh` runs every `.cktest` under this
directory through `ckc test`, which reads each one in memory, and every one
must pass. `tests/cktest_parked` holds the old suite and the tests of what the
compiler does not deliver yet, such as a pass not built yet, which nothing
runs. A parked test moves here, ported to the format below, when the compiler
passes it. A test of what the compiler delivers is never parked to turn the
gate green: the compiler or the test gets fixed.

## The run of a test

A `test fn` is a root, as `main` is: the start of a run of its own, with its own bounded stack, which `ckc test` builds
and runs as `ckc run` builds and runs main's. It takes nothing and answers `Unit`, and it has `Assert` in its row
without writing it. The check, the proofs and the lowering start at every root at once, so a function several roots
reach is proven once, and a claim of a root is judged at the root, which no call reaches. A binary starts at one root
and holds only what it reaches, so the program `main` starts holds no test. A test whose program runs either holds one
`test fn`, which calls main and takes its word, or holds none and runs the program `main` starts, as `ckc run` runs it:

```
test fn runs() -> Unit {
  let returned: Int = main();
}
```

Each run of a test works in a directory of its own: the test runner makes it, empty, before the run starts, runs the
program in it, and removes it with all it holds once the run ends, for each of the two runs the inspector makes. A
relative path the program names lies inside it, so a test that writes files writes them there, never cleans them up,
and finds none another run left.

A test's run calls mocks. A module that provides an effect may hold a `mock { … }` beside its functions: one function
for each operation of the effect, of the operation's types, any other functions a test sets it up with, and its state as
`let mut` fields, each built of literals and constants. Wherever a test's run calls an operation, through any chain of
calls, it calls the mock of the provider that answers it, when the provider holds one, and the provider's own function
when it holds none, as Crash answers `Assert`. The run `main` starts never calls a mock. A function a test's run calls
whose calls reach a mock is an instance of its own, marked after its name and after each of its slots, as `fn
main.mocked` and `main_greets.mocked`; a function of a mock is labelled under its module, as `fn Book::mock.note`. The
state of a mock lies in writable static data, which each run starts at its fields' values: only the mock's functions
write it, by its bare names, and only a test reads it, as `Book::mock.count`. Only a test calls a function of a mock by
its path, as `Book::mock.start(5)`, to set up the state the run starts from, or the input the mock answers with.

Every line that speaks of the run speaks of that run: `returns:` is what main returned to the test, and `crashes:`,
`frame`, `touches`, `stderr`, `binary` and `memory` hold of it. The test's frame sits under main on the stack, so the
`stack` line counts it: it names one word, `returned`, so it takes 0 + 8 + 8, its return address and the register it
saves, as `entry 8, fn runs 16, fn main …`. The entry is the function the crt's `_start` calls, which calls the root and
answers the run's exit status; a test's entry names no word, and takes the 8 bytes of its return address, while main's
takes the Int main returns into a register it saves, 0 + 8 + 8. A test that holds no `test fn` speaks of the program
main starts: a test that only checks, pinning refusals, warnings, HIR or flow, and a test that runs the program as a
user runs it, with the real providers and no mock, its `# stdin` on its standard input. Its `returns:` is the Int main
returns, and the run exits with its low 8 bits, as Linux keeps them; its `frame`, `state` and `memory` lines hold of
that run.

## Format

A line that is exactly one of these headers starts a section. A section runs to
the next header. Text before the first header is ignored.

- `# optimised` compiles the test with the optimisation passes, as `ckc build` does. It holds no lines: the text after
  it, up to the next header, is ignored. A test without it runs without the passes.
- `# page: /<path>` holds one file of the project at `<path>`. Trailing blank lines are dropped. `/project.ck` is the
  project file. A page ending in `.ckh`, such as `/Util.ckh`, is a header of its module, its public surface. A page in
  a folder, such as `/Game/Net/Bla.ck`, stands in that folder of the project, its namespace. A page under `/stdlib/`,
  such as `/stdlib/Types.ck`, replaces that unit of `tests/stdlib` for this test alone, so no project folder is named
  `stdlib`.
- `# refusals` holds one line per refusal, `<code>: <line>, <column>`. `ckc check` must report exactly these refusals, in this order, and no other, so a spurious refusal fails the
  test. Every test is held to it: a test without the section holds only when its program checks with no refusal.
- `# warnings` holds one line per warning, `<code>: <line>, <column>`. `ckc check`, which proves the program, must
  report exactly these warnings, in this order, and no other. Every test is held to it: a test without the section holds
  only when its program gets no warning. A warning is arithmetic the proofs cannot show is safe, or a branch they show
  never runs: `E0795` an answer that
  may overflow its integer type, `E0790` a float that may round to no integer of its type, past it or a NaN or an
  infinity, as `x.truncate()` rounds it, `E0796` a divisor that may be 0, and `E0797` a shift amount that may pass the
  width. Its line and column are where the source writes the claim: for `E0795` where the operation starts, at its first
  operand; for `E0790` where the rounding's leaf starts; the divisor or the amount for the other two. A claim of a value
  its function computes from its parameters alone, reading at least one, is what the function requires of its callers,
  unless the function is a root, lies on a call cycle or no call reaches it: each call proves it with the values it
  passes, or, when those come from its own function's parameters, passes it on to that function's callers. Such a value
  may read a field of a parameter, as `cell.y * 8`, a local an `if` or a `match` chooses between such values, as `chosen
  + 1`, which each call proves for every choice, or the result of a call, as `twice(x) * 2`, which is the callee's own
  result over what that call passes. A value a loop computes, in a function that reads words alone, is one too: a call
  that passes known words knows it by running the body on them, and each function the body calls, as the `widen` of a
  Decimal multiplies its units once per place. A test of a call to a function that answers a Bool narrows its arguments on each
  edge as the test written inline does: what the callee's body proves of its parameters on the way to each answer, so
  `if inside(x)` bounds x as `if x >= 0 && x < 8` does. The warning then lands at the call that does neither, where the
  call starts, naming the claim and its function, and never at the claim. A call that knows every value it passes but
  the counts of levels its caller counts as the program runs leaves no value to blame: the claim warns where it is,
  once. A claim whose value reads no parameter is no requirement, since no call's values bound it: it warns at the
  claim, in its own function. A claim inside `T::checked`,
  `T::wrap` or `T::clamp` that they answer is no requirement. A value a coercion `::<T>` narrows that the proofs cannot
  show fits is no warning: `ckc check` refuses it, `E0840` at the value, and the program does not build. `E0802` is a
  written branch that never runs, the `then` or the `else` block of an `if` or an arm of a `match`: the facts before it
  show no value that reaches its test takes it, and no other path reaches it. It lands where the branch starts, at the
  `{` of an `if`'s block and at the `|` of a match arm. A branch inside one that warns does not warn again. A branch of
  a generic function warns only when it never runs in every instance that holds it. A branch the checker knows is dead
  is no code and never warns. A count the
  compiler keeps itself, of a loop's rounds, a comprehension's elements or a recursion's levels, never warns: the
  compiler bounds it. Its author derives each line from the program, never from what the compiler prints: an operation
  warns unless the types of its operands, what its callees return over the values passed, the constants it reads, the
  elements of the constant lists it walks, the tests on the path before it, and the loops around it keep every answer
  inside the type. A test, or a check that runs, of a local plus or minus a constant, or of a copy of a local, bounds
  that local too, until either is written again: past `if i + 1 < n`, i and a second `i + 1` are bounded as well.
  What an effect operation answers comes from the world, so the proofs know it only by its type, whatever its
  provider's body says: a cktest that needs a value the proofs cannot know reads it from an operation, as
  `World::hide(5)` of an effect `World` whose provider answers 5. A float is known as the literal it holds and by the
  comparisons on the path before it, ordered as IEEE 754 orders floats: a comparison that holds rules out a NaN, since
  every one with a NaN fails but `!=`, and one that fails bounds only the numbers. A float from arithmetic may be any
  float. A loop keeps a local it never writes as it entered, and a local each pass moves by a bounded amount within
  where it entered moved by that amount on each of the loop's passes, which its counter's test bounds: wherever a pass
  starts, that is up to every pass, the last one that leaves the loop included.
- `# stdin` holds what the test's run reads on its standard input: each line of the section is one line of input, given
  in UTF-8 with its line break, 10, and the input ends after the last. `# stdin, no final line break` gives the same
  lines but the last without its line break, as a file whose last line has none. Trailing blank lines are dropped, as
  a page's are, and the lines may take at most 65535 bytes, which the pipe the inspector writes them into holds. Both
  runs under the inspector read the same bytes. A test without the section gives its run no byte: its first read finds
  the end of its input.
- `# http` holds requests and their answers, in pairs of lines: the request, its method and its path, as
  `GET /hello`, then the answer it gets, its status and its body, as `200 Hello, world`, or the status alone for an
  empty body, as `404`. The test builds its program and serves it as `ckc serve` does, on the port its config writes,
  sends each request in order as an HTTP client sends it, and holds each answer to its line. After the last it sends
  none for 300 ms, across which the program, whose actors have no work, may spend at most 30 ms of the processor: its
  event loop sleeps in the kernel until a request comes, and never spins. Then it closes the program's transport, and
  the program must end with status 0. A process serves one test at a time, so two tests
  never bind a port at once. A line starting with `//` is a comment.
- `# expected:` holds one expectation per line:

| Line | Holds when |
|---|---|
| `check clean` | `ckc check` prints `is clean`: the whole pipeline from the parse to the lowering into LIR refuses nothing, and its warnings print beside; every `.ck` and `.ckh` page must also round-trip |
| `check <text>` | `ckc check` output contains `<text>` |
| `check --verbose <text>` | `ckc check --verbose` output contains `<text>`: a refusal's source line, caret and help |
| `memory <text>` | `ckc memory` output contains `<text>` |
| `memory at <file>:<line>:<column> <text>` | `ckc memory <dir> <file>:<line>:<column>` output contains `<text>`: the layout of what the place names. A name written there, from its first character to the place just past its last, names the declaration it refers to; any other place names the innermost declaration that holds it. A record, a data type, a variant inside its data type, which names the variant alone, or a function or a lambda, whose frame is followed by its call stack, the line `calls`: the deepest chain of calls down from a call of it, its own frame first |
| `assembly <text>` | `ckc assembly` output contains `<text>`: the x86 assembly `ckc build` links, as the emitter wrote it |
| `assembly main <text>` | `ckc assembly <dir> main` output contains `<text>`: the text of `main` alone, between its `.type` and its `.size` line |
| `assembly at <file>:<line>:<column> <text>` | `ckc assembly <dir> <file>:<line>:<column>` output contains `<text>`: the text of the function the place names, found as `memory at` finds its frame, each instance's for a generic one; or, when the binary holds no code for it, the refusal E0981 that says why, as for a function the optimisation inlined |
| `flow <line>` | a line of `ckc flow` output is exactly `<line>`: one claim a run-time check makes, as `main 5:28 xs[i] inside 5  proven: <fact>` when the proofs removed the check, `main 5:28 xs[i] inside 5  checked at run time` when it still runs, or `known 6:48 127 + 1 fits -128 to 127  fails, answered without a check: <fact>` when a claim a named arithmetic function answers, as `T::checked(e)` or `T::wrap(e)`, fails whenever it is reached, so its path goes straight to its answer, the IntegerBound or the cut value, and no check runs, or `add 3:33 a + b fits -2147483648 to 2147483647  proven at every call` when the claim is a requirement every call proves; a requirement, as `add requires a + b fits i32`, or `next requires a + b fits i32 in add` for one a function passes on, naming whose claim it is, once for each value it passes on, however many of its calls pass it; or how a call meets a requirement of its callee, as `main 9:22 add(count, 1) for add requires a + b fits i32  proven: <fact>`, `passed on to the callers of next`, or `checked at run time` |
| `reason <code>: <line>, <column>: <words>` | a diagnostic `ckc check` reports at the place, of the code, rests on the reason `<words>`: what the IDE shows of it beside the source, which the terminal does not print. A diagnostic of a claim the proofs could not show rests first on `the value lies in <lo> to <hi>`, what they know of the value the claim checks, then on each fact that bounds an end of it, as `the test x < 100 at 6:7`; a fact the source states ends with `at <line>:<column>`, where it does, as the declaration of a local whose type bounds it |
| `flow --verbose <text>` | `ckc flow --verbose` output contains `<text>`: a warning's or an `E0840` refusal's source line, caret and help |
| `hir <line>` | a line of `ckc hir` output is exactly `<line>`: the HIR of the project's files, one line per module header and per item, so a line pins a whole item |
| `hir --spans <line>` | a line of `ckc hir --spans` output is exactly `<line>`: the same HIR with every node marked by its span, `+synthetic`, `+grouped` and `+braceless` |
| `hir --symbols <line>` | a line of `ckc hir --symbols` output is exactly `<line>`: a name, as `Main.ck:4:9 total -> local total Main.ck:3:9`, with what the resolver resolved it to; a local's owner, as `Main.ck:3:9 total in function main Main.ck:2:4`; a lambda's owner and captures, as `Main.ck:5:13 lambda in function main Main.ck:2:4 captures local total Main.ck:3:9`; the witness and the method of a stdlib operator's `trait.add(a, b)`, as `Operators.ck:81:29 add -> method Add::add Prelude.ck:12:7`; or `refusal …`, a name it refused |
| `binary <text>` | `ckc binary` output contains `<text>`: the stack the built binary asks the crt to map and commit at start, read from its own symbol table, as `stack     471 B   ck_stack_bytes, absolute` |
| `returns: <n>` | the test's run, under the inspector, reaches main's return to the test, and the Int main returns holds `<n>` in all 64 bits, as `returns: 78498`; the test then returns, and the run exits 0, or, run from main with no `test fn`, exits with the low 8 bits of `<n>`: see below |
| `crashes: <status>` | the test's run, under the inspector, crashes, in main or in the test after main returns, and exits `<status>`, one of two: a raise or a failed assert is `crashes: 101`, and a run the machine cannot give its stack is `crashes: 102` |
| `stderr <text>` | the program, run under the inspector, writes `<text>` on stderr |
| `frame fn <label> at entry: <local>` | when the first call of the function enters, in the real built binary run under the inspector, with its frame entered and every parameter in its slot, the frame holds the local as `<local>` says: see below |
| `frame fn <label> at return: <local>` | the same, when the first call of the function that returns begins to return, while its frame still holds every slot; when calls of it nest, that is the innermost |
| `state <name> (<bytes>) at entry of fn <label>: <parts>` | when the first call of the function enters, in the real built binary run under the inspector, the state's static object holds the parts: see below |
| `state <name> (<bytes>) at return of fn <label>: <parts>` | the same, when the first call of the function that returns begins to return |
| `state <name> (<bytes>) at exit: <parts>` | the same, when the process exits, however it ends, a crash included: the state the run leaves |
| `touches: <n> B` | the run of the real built binary touches exactly the deepest `<n>` bytes of its stack, from the top the crt committed, as the inspector measures them; `touches: none` when the program stops before `_start` calls `ck_entry` |
| `typecheck: <code>` | `ckc run` reports a failed build that names `<code>` |
| `no <verb> <text>` | the line `<verb> <text>` does not hold: the verb's output does not print `<text>`, as `no memory fn down` holds when no function `down` is left to lay out |

Blank lines and lines starting with `//` are comments. Any other line fails
the test.

A `memory` line of a function's frame says where each named slot lives. A slot in memory is spelled at its offset in
the frame, as `main_xs List<Int, size: 4> @0 (40)`. A slot in a register lives there for the whole function and takes no
byte of the frame, so it has no offset, and is spelled `in register`, as `sum_total Int in register`: which register
the allocator chose is not a rule of the language, so no line names it. A frame whose slots all live in registers is
`size 0`. A parameter its caller passes on the stack is spelled at its offset in the incoming area, `incoming @0`,
followed by `in register` when it lives in a register once it arrives. Each temporary that lives in the frame is a slot
of its own after the named slots, spelled at its offset with its type and the file, line and column of the source it
came from, as `temporary Int @24 from Main.ck:4:9`, or `lowered from Main.ck:4:9` for one a lowering made with no source
of its own, which names the node it was lowered from. The frame's size counts only the bytes it holds, and the `stack`
line counts for each function its frame, its return address and a word for each register it saves.

Two lines speak of a frame, each from its own witness. A `memory` line is the compiler's account of itself: the layout
`ckc memory` reports, which a layout bug that loads and stores alike would report just as surely. A `frame` line is the
machine's: the test runner runs the binary a user runs under Linux's ptrace, pauses it, and reads the frame's own bytes,
as `src/CkLang.CLI/StackInspector.cs` says. Its author derives every offset and every value in it from the language's
rules, never from what the compiler prints:

```
frame fn main at return: a Tag @0 (10) = u8 @0 3, bytes @1 "abc", i16 @8 39
frame fn digits at entry: g Int incoming @0 (8) = i64 @0 7
frame fn main at return: p 8:11 Point @16 (16) = i64 @0 30, i64 @8 40
```

The function is labelled as in a `memory` line. The local is one the source names that lives in memory, by its name
and, when two locals of the function share it, by the line and column of its declaration, as `p 8:11`. Then its type as
the source writes it, each size a constant names spelled as its value, its offset from the frame's base, %rsp at the
pause, as `@0`, or for a parameter its caller passes on the stack from the base of the incoming area, as `incoming @0`,
and the bytes it takes. After the `=` come its parts, each at its offset in the local, one after another and apart by `,
`: an integer as its stored format, `i8` to `i64` or `u8` to `u64`, little-endian, as `i16 @8 39`; an IEEE 754 binary32
as `f32` and a binary64 as `f64`, its 4 or 8 bytes compared bit for bit, its value written as a decimal number, which
stands for the value of its format nearest it, as `f32 @0 0.1`, `f64 @8 0.1` or `f64 @8 -0.0`, as `inf` or `-inf`, or as
a NaN by its encoding, a hex digit for each 4 of its bits, as `f32 @4 nan(0xffc00000)` or `f64 @16
nan(0xfff8000000000000)`, so the sign of a 0 and the sign and payload of a NaN are checked exactly; a run of bytes as
printable text, as `bytes @1 "abc"`; and a list's occupancy bits as `bits`, a `1` for each filled slot and a `0` for
each empty one, slot 0 first, as `bits @0 1101`: they take the bytes that hold the bits written, bit i being bit i mod 8
of byte i / 8, and every bit of those bytes past the ones written must be clear, so `bits @0 11` of a list of 8 says its
other six slots are empty. A record's parts are its fields, a list's its bits and then each slot it holds, a data
value's its tag and then the fields of its variant, a union's its tag and then the value of its side, and a string, a
list of bytes, its bits and its bytes. A union lays out as a data value does, and the tag of a side is its place among
the sides ordered by how each spells its identity, ordinal, as `i64` for `Int`: `Int or NoPath` tags NoPath 0 and Int 1,
however its sides are written.

The line holds when the binary's frame table puts that local of that type at that offset with those bytes, and the bytes
the inspector read there at the pause hold each part. The table is the compiler's word for where to look, carried in a
section of the binary that the program never maps; the offsets and the values come from the line, so a local the
compiler put somewhere else, laid out otherwise than the rules say, or written with another value, fails the line. A
pause reads the first time the program reaches its point: `at entry` speaks of the first call that enters, and `at
return` of the first call that returns, which is the innermost when calls of the function nest, as a `rec<N>` that
stacks frames nests them. The program runs twice, under two paints of its stack, and a part whose bytes the two runs
read apart holds the paint, a byte the program never wrote, which fails the line: a padding byte, or a slot no write
reached, holds no value. A local in a register is not read: a `frame` line names only a local the frame holds.

A `state` line is the machine's reading of a state, in the spirit of a `frame` line. A state is one static object of the
program, at an address the binary fixes: an actor's, whose fields, its marks and its mailboxes lie on cache lines of its
own, or a mock's, whose fields lie so too. It is named as `memory` names it, an actor by its name and a mock by its
module, as `Counter` or `Book::mock`, then the bytes it takes in parentheses, whole cache lines, then where the run is
paused, then its parts, spelled as a `frame` line spells them, each at its offset in the object:

```
state Counter (256) at entry of fn RoundRobin::round.mocked: i64 @0 0, u8 @8 0, bits @16 11111, i64 @24 1, u8 @48 1
state Counter (256) at return of fn main.mocked: i64 @0 5, u8 @8 1, bits @16 00000, bits @184 00000, i64 @232 0
state Counter (256) at exit: i64 @0 5, u8 @8 1, bits @16 00000
state Book::mock (64) at return of fn Book::mock.note: i64 @0 1
```

A mailbox is a record of the stdlib's: an `OrderedMailbox` or an `UnorderedMailbox`, whose calls are a list, its bits,
then each slot, a `Call` of its message, its ticket, its state, its frame and its answer, and an `OrderedMailbox` adds
its order, a `Ring` of the slots in send order. A slot a part names is read from its offset, and a slot whose bit is
clear holds what its last call left or nothing, so a line names only slots whose bit is set. A paused call's slot holds
its frame, whose tag is its await point. The line holds when the binary's table of states puts a state of that name at
that size, and the bytes the inspector read there at the pause hold each part. The table is, like the frame table, the
compiler's word for where to look: the address, the bytes, and the bytes the run starts with, each run of them as an
offset and a length. The sizes, the offsets and the values come from the line. A state starts the run with its fields'
values and each mailbox's bits clear; every other byte of it, a slot or padding, is one the program has yet to write.
Under each of the two paints the inspector paints those bytes at `ck_enter`, where it paints the stack, so a part whose
bytes the two runs read apart holds the paint, a byte the program never wrote, which fails the line, and a program that
reads such a byte answers differently under the two paints, which fails the run. Only a state a pause names is painted.
A pause at entry or at return reads the first time the program reaches its point, as a `frame` line does; a pause at
exit reads when the process exits, which is the only point a run that crashes before it returns ever reaches.

Two lines say how the run of a test ends, and a test whose program runs holds exactly one of them. main returns an
`Int`, and the checker refuses any other result type with E0799. A `returns:` line is the machine's account of the Int
main returns to the test: the test runner runs the binary a user runs, unchanged, under Linux's ptrace, and reads the
word main returned from %rax at main's first return, where the word is whole in %rax and main's frame still holds every
slot, before any instruction reads it, as `src/CkLang.CLI/StackInspector.cs` says. The test calls main once. Its author
derives the value from the program and the language's rules, never from what the compiler or the binary prints. The line
reads all 64 bits, so a main that returns 300 fails `returns: 44`. A value no Int holds, as a u64 past 2^63 - 1, is
checked inside the program, which returns what its check answers. The test then returns, and its run exits 0: the line
holds that too. A `crashes:` line says the run crashes, in main or in the test after main returns: a raise exits 101
from the program's raise stub, a failed `Assert::that` writes on stderr its file, line and column and the call as the
source writes it, `Main.ck:7:22: Assert::that(amount <= balance) failed`, and exits 101 from the raise stub, which
nothing traps, and a run the machine cannot give its stack exits 102 from `_start`, before the test runs. Those are the
only ways the language ends a run early, so a `crashes:` line names no other status: a fatal signal is the compiler's
defect or the machine failing under the program, and no test states one. The program runs twice, under two paints of its
stack, and a bit of main's result that the two runs read apart came from the paint, which fails the line.

Three lines speak of the stack, each from its own witness. A `memory stack` line is the compiler's account: the bytes
the deepest call chain can take, and past it the most a call into the crt takes, a raise's 23 bytes, which cover a write
to stdout's 8. A `binary stack` line is what the built binary asks the crt to map and commit, read from its own symbol
table. A `touches:` line is the machine's: the test runner runs the binary a user runs, unchanged, under Linux's ptrace,
and `src/CkLang.CLI/StackInspector.cs` says how it measures and why the measure is exact to the byte. Its author derives
it from the chain the run takes, from the test down: each frame on it, the return address its call pushes, the registers
it saves, and how far down its frame the run writes. Each instance on the chain is a frame of its own, though several
are instances of one function: `==` on two lists of strings stacks the list's `equals` at the string, and on it the
list's `equals` at the byte, one frame for each level the type nests, and no `rec<N>` counts them, since no instance
reaches itself. The instances of a function that lie on a cycle of instances count their frames together under its one
N, and a call from an instance on no cycle enters the recursion afresh. A run that raises nothing and writes nothing to
stdout touches none of those 23 bytes, so it touches at most the `stack` line's bytes less 23, all of them when it takes
the deepest chain and writes the lowest word of the last frame. A write to stdout touches the 8 bytes its call into the
crt pushes below its frame. A raise touches its %rsp rounded down to 16, and the 8 bytes its call into the crt pushes
below that, and so does a failed assert. The program runs twice, under two paints of its stack, and both runs must
answer the same. Whatever its lines say, every test whose program runs holds the language's promise: the run touches no
more of its stack than the binary reserves, else the test fails.

Each function's frame in `ckc memory` output is followed by its call stack, a `calls` line, the compiler's account too,
as `calls     312 B   fn down 80 x 3, fn first 32`: the deepest chain of calls down from a call of the function,
entered afresh, its own frame first. The `calls` line of a root is its run's chain, the `memory stack` line less the
entry and the crt, so a `touches:` line derived from that chain checks it against the machine.

Three lines speak of what the Supervisor registers beside the stack, all from the compiler's account. A `memory actor`
line is one actor the config lists, as `actor Counter  size 256  align 64   received Int as i64 @0, actor.stopped Bool
@8, actor.crashed Bool @9, actor.mail0 OrderedMailbox<Tick, Unit, Unit, slots: 5> @16, 8 B to fill its last line`: the
one object of the record its state is, which lies on cache lines of its own, so its size is the record's rounded up to
whole lines and its alignment a line's. Each field of its state lies at its offset, by its name: the ones the source writes,
then the marks the Supervisor sets, `actor.stopped` and `actor.crashed`, then each receive's mailbox, the one the config
picks, which a send posts its message into; the bytes past the record that fill its last line end the line. A `memory
Call<...>` line lays out one call a mailbox holds, as any record's line does. A `memory registered` line sums the
actors, and the `memory` line after it adds them to the stack, the program's whole memory, as `memory    935 B   stack
871, registered 64`.

A compiler test runs without the optimisation passes, so every call is a call and every function its own frame: a test
of a fundamental speaks of what the program does and of each function's own frame, never of what an optimisation
decided. A test whose subject is an optimisation asks for the passes with a line `# optimised` of its own; `ckc build`,
`ckc run` and the corpus always run them. An optimisation never changes what the program does or what the compiler says:
the proofs judge the program as it is written, with its calls, and every `check`, `flow`, warning and refusal line
speaks of that program. Only the lines of memory and the stack see the optimised program: `memory`, `frame`, `binary`
and `touches`.

Inlining is one of the passes. After the proofs, it inlines a call when its callee is called from one place in the
whole program, or is a small leaf: a function whose source makes no call and whose MIR holds at most 8 statements,
`Inlining.Small` in `src/CkLang.Compiler/mir/Inlining.cs`. It never inlines a call of an instance of a root, which
stays for its own run, as `main.mocked` stays the function a test's run returns from; of a function that recurses,
whose copies would never end; or of an effect's operation, which the world answers. It inlines nothing into a caller
that recurses, since each level stacks its frame and a copy would grow every level. Callees are inlined before their
callers, so a chain of such calls lands in the first caller that stays. A callee's body runs in its caller's frame:
its locals are the caller's, labelled under the caller, as `main_pair`, and they take the caller's registers and bytes
as the caller's own locals do. A function whose every call is inlined, and that is no root, leaves the program: it has
no `memory` line and no `frame` line, and the `stack` line does not name it.

Folding is another, and it runs after inlining. A local written once with a constant and otherwise only read is that
constant, a leaf over constants is its answer when it fits, and a branch whose test compares two constants jumps where
it goes; blocks no jump reaches and locals nothing names any longer leave the function, so a callee's branch on a
parameter its caller passes as a constant leaves the caller's copy, and a function no root reaches once its calls left
leaves the program, as one whose every call is inlined does. A leaf whose answer fails its claim stays and raises when
it runs. It decides no dead code: a branch the checker knows is dead is no code in any test, optimised or not, as its
calls are no call sites.

A function is labelled by what it is, the same in `memory`, `flow` and the HTML page. A function is `fn first`, and an
impl's method `fn Area<Rect>::area`, under the trait its impl answers. A function outside main's module is labelled
under its module, as the source writes the path to it: `fn Util::double`. An instance follows its declaration with what
makes it that instance, in angle brackets, spelled as every type spells its arguments: the concrete type of each type
parameter by its position and the number of each value parameter named by its part, then the function passed for each
parameter of type `Fn`, each labelled the same way, as `fn keep<Point>`, `fn front<n: 2>`, `fn count<isOdd>` or
`fn count<main.lambda1>`.
A type is spelled by what it is, never by an alias a call wrote, so an instance at `Int` is `fn keep<i64>`, and its
slots of that type are `i64`. A lambda is its function's label, at the function's types, followed by `.lambdaN`, N
counted from 1 in source order among the lambdas the function holds, as `fn main.lambda1` or `fn apply<i64>.lambda1`,
then the function passed for each parameter of type `Fn` of its own, and of a lambda around it that it reads, in angle
brackets, as `fn main.lambda1<give>`. A lambda's parameter is spelled as the slot it takes its type from: by what it is
where a type parameter pins it, and as written where the lambda or the callee's `Fn(Int)` writes it. A binding a pattern
takes from a field of a data type or a record at a pinned type is the field's type, so it is spelled so too. A data type
is one type however its arguments are written: `Option<Int>` and `Option<i64>` have one layout entry, `Option<i64>`,
whichever the source names first, while a slot written `Option<Int>` keeps its alias, as `Option<Int as i64>`. A size is
a value, so a size a constant names is spelled as its value: with `const cells: Int = 64;`, a slot written
`List<Bool, size: cells>` is `List<Bool, size: 64>` in every `memory` and `frame` line, and a value parameter a call
pins through it is `64`, as in `fn greet<n: 64>`. A slot is labelled by its function's label, as `count<isOdd>_n` or `main.lambda1_n`, and a `let` by
the label of the function or lambda that holds it, as `main.lambda1.total`. An instance a recursion makes by passing a
lambda of its own function, one level deeper, carries its depth from 2 on: last in its label, as `fn
wrap<wrap<main.lambda1>.lambda1>#2`, and after the name of each of its slots, as `wrap<wrap<main.lambda1>.lambda1>_n#2`.
The assembly symbol spells the same parts, each function by its own symbol, as `ck_Main.count<ck_Main.isOdd>`.

Whatever its lines say, a test whose project parses also holds four invariants: every node of its HIR lies in the
node that holds it, every slot a node holds is one it lists to the phase that seals it, every name points at the one
symbol its declaration holds, and every local and lambda is owned by the very symbol its enclosing declaration holds,
as `src/CkLang.Compiler/driver/Invariants.cs` says. `ckc invariants <dir>` holds a project on disk to the same set.

```
# page: /project.ck
mod Project

const name: String = "comparisons_never_chain";
const deps: List<String> = [];

# page: /Main.ck
mod Main

fn main() -> Int = if 1 < 2 < 3 { 1 } else { 0 }

# refusals
E0146: 3, 29
```
