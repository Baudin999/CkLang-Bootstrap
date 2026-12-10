# The ckc tool

`ckc` is one command with a verb for each thing you ask of a project:

```text
ckc <verb> <path>... --stdlib <dir> [--verbose] [-o <out>] [--spans | --symbols] [--html] [--times]
ckc ide --path <dir> --stdlib <dir> [--port <n>]
```

The path is a project's directory, or for some verbs a file. `--stdlib` is required; the launcher the install writes
adds it, so the commands below leave it out.

This chapter uses three small projects. `square` computes the area of a rectangle:

```ck 03-the-ckc-tool/square/Main.ck
mod Main

// A point on a grid of whole numbers.
record Point { x: Int, y: Int }

const origin: Point = Point { x: 0, y: 0 };
const far: Point = Point { x: 3, y: 4 };

// The area of the rectangle whose opposite corners are the two points.
fn area(from: Point, to: Point) -> Int = (to.x - from.x) * (to.y - from.y)

// The rectangle from (0, 0) to (3, 4) is 3 wide and 4 high: its area is 12.
// returns: 12
fn main() -> Int = area(origin, far)

// Swapping the corners flips the sign of both sides, so the area stays the same.
test fn the_corners_may_come_in_either_order() -> Unit = Assert::that(area(far, origin) == 12)
```

`overflow` adds up a list, and `mistake` answers a `Bool` where it promised an `Int`. They come up below.

## check

`ckc check` runs every stage that can refuse a program or warn about it: the parse, the names, the types, the effects,
the proofs and the lowering. It builds nothing.

```sh
ckc check square
```

```output 03-the-ckc-tool/square check
ckc: square is clean
```

Use it the way you would use a type checker: after every change.

## Reading a diagnostic

```ck 03-the-ckc-tool/mistake/Main.ck
mod Main

// main promises an Int and answers a Bool.
// refuses: E0702: 5, 20
fn main() -> Int = true
```

```output 03-the-ckc-tool/mistake check
mistake/Main.ck:5:20: error[E0702]: this is Bool, but Int as i64 is expected here
```

A diagnostic is one line: the file, the line and the column, whether it is an `error` or a `warning`, its code in
brackets, and one fact. An error stops the build. The code names the rule, so the same mistake always has the same
code. `--verbose` adds the source line, a caret under the place and a line of help:

```output 03-the-ckc-tool/mistake check --verbose
mistake/Main.ck:5:20: error[E0702]: this is Bool, but Int as i64 is expected here

5 | fn main() -> Int = true
  |                    ^^^^

Write a value of the expected type.
```

A warning does not stop the build. It names something the compiler could not prove. In `overflow`, the sum of the
list's numbers may pass the largest `Int`:

```ck 03-the-ckc-tool/overflow/Main.ck
mod Main

// The numbers of a list, added up.
fn total(xs: List<Int, size: 4>) -> Int {
    let mut sum: Int = 0;
    for x in xs {
        mut sum with sum + x;
    }
    sum
}

// 1 + 2 + 3 + 4 is 10.
// returns: 10
fn main() -> Int = total([1, 2, 3, 4])
```

```output 03-the-ckc-tool/overflow check
ckc: overflow is clean
overflow/Main.ck:7:22: warning[E0795]: `sum + x` may overflow `i64`, and the program crashes at run time if it does
```

The program builds, and the addition carries a check that crashes the run if it overflows.

## build and run

`ckc build square` compiles the project and links a native binary. `ckc run square` builds the binary and runs it.
The run exits with the low 8 bits of the Int `main` returns, 12 here.

`ckc serve web` builds a program of web actors and answers HTTP for it on the port its config writes, until Ctrl-C;
[Actors](12-actors.md) shows one.

## test

`ckc test` runs every `test fn` of a project, each as a run of its own, and prints one line per test:

```sh
ckc test square
```

```output 03-the-ckc-tool/square test
ok    square::the_corners_may_come_in_either_order
tests: 1 passed, 0 failed
```

Before its tests it prints the warnings of the project's compile, as `ckc check` prints them; a warning fails no
test. It takes several paths at once. A `.cktest` file is a test of the compiler itself, in the format of the
compiler's own test suite; you will not need one to write programs.

## memory

`ckc memory` prints the layout the compiler computed: every record, data type, local and function frame, then every
byte the stack takes along its deepest chain of calls. Name a record or a local after the project to print it alone:

```sh
ckc memory square Point
```

```output 03-the-ckc-tool/square memory Point
Point     16 bytes, align 8

  @0  x  Int as i64    8
  @8  y  Int as i64    8
```

A `Point` is 16 bytes, aligned to 8: `x` at offset 0, `y` at offset 8, each an `Int`, which is an `i64`.

A place in the source, its file, line and column, names what is declared there, or what the name written there refers
to: `Main.ck:4:9` is the declaration of `Point`, and `Main.ck:10:13` its use in `area`, which name the same record:

```output 03-the-ckc-tool/square memory Main.ck:4:9
Point     16 bytes, align 8

  @0  x  Int as i64    8
  @8  y  Int as i64    8
```

A place in a function names the function: its frame, then its call stack, the deepest chain of calls down from a call
of it, each function on it with the bytes a call to it takes on the stack:

```output 03-the-ckc-tool/square memory Main.ck:14:4
fn main   32 bytes, align 8

  @0        temporary  Int as i64    8  from Main.ck:14:20
  @8        temporary  Int as i64    8  from Main.ck:10:43
  @16       temporary  Int as i64    8  from Main.ck:10:61
  @24       temporary  Int as i64    8  from Main.ck:10:42
  register  main_from  address       0
  register  main_to    address       0

calls     88 bytes

  fn main      88
```

`main` calls nothing: `area` is inlined into it, as the assembly below shows, so its work sits in main's frame.

`ckc memory square --html` draws the whole program's memory as one HTML page.

## binary

`ckc binary` builds the program and prints the stack its binary asks for at start, read from the binary itself:

```output 03-the-ckc-tool/square binary
stack     127 B   ck_stack_bytes, absolute
```

The stack is a number the compiler computed, and the binary carries it.

## assembly

`ckc assembly` prints the x86 assembly `build` links, the whole program as the emitter wrote it. Name a function after
the project to print only its text:

```sh
ckc assembly square main
```

```output 03-the-ckc-tool/square assembly main
	.type "ck_Main.main", @function
"ck_Main.main":
	push %rbx
	push %rbp
	push %r12
	push %r13
	push %r14
	push %r15
	sub $32, %rsp
".Lck_Main.main_entry":
".Lck_Main.main_block0":
	lea ".Lck_static_0"(%rip), %r12
	lea 0(%r12), %r13
	lea ".Lck_static_1"(%rip), %r14
	lea 0(%r14), %r15
	mov %r13, %rbx
	mov %r15, %rbp
	jmp ".Lck_Main.main_block2"
".Lck_Main.main_block1":
	mov 0(%rsp), %rax
".Lck_Main.main_return1":
	add $32, %rsp
	pop %r15
	pop %r14
	pop %r13
	pop %r12
	pop %rbp
	pop %rbx
	ret
".Lck_Main.main_block2":
	movq 0(%rbp), %rax
	sub 0(%rbx), %rax
	mov %rax, 8(%rsp)
	movq 8(%rbp), %rax
	sub 8(%rbx), %rax
	mov %rax, 16(%rsp)
	mov 8(%rsp), %rax
	imul 16(%rsp), %rax
	mov %rax, 24(%rsp)
	mov 24(%rsp), %rax
	mov %rax, 0(%rsp)
	jmp ".Lck_Main.main_block1"
	.size "ck_Main.main", .-"ck_Main.main"
```

`main` holds the whole of the program. `area` is inlined into it, so its two subtractions and its multiplication sit
here, and no function of its own is left: `ckc assembly square area` answers E0981, because the binary holds no code
for it.

## flow

Every operation that could fail at run time, an overflow, a division by zero, an index past the end, is a claim. `ckc
flow` prints each claim and what became of it:

```output 03-the-ckc-tool/square flow
area 10:42 (to.x - from.x) * (to.y - from.y) fits -9223372036854775808 to 9223372036854775807  proven at every call
area 10:43 to.x - from.x fits -9223372036854775808 to 9223372036854775807  proven at every call
area 10:61 to.y - from.y fits -9223372036854775808 to 9223372036854775807  proven at every call
area requires to.x - from.x fits i64
area requires to.y - from.y fits i64
area requires (to.x - from.x) * (to.y - from.y) fits i64
main 14:20 area(origin, far) for area requires to.x - from.x fits i64  proven: the value is 3
main 14:20 area(origin, far) for area requires to.y - from.y fits i64  proven: the value is 4
main 14:20 area(origin, far) for area requires (to.x - from.x) * (to.y - from.y) fits i64  proven: the value is 12
the_corners_may_come_in_either_order 17:71 area(far, origin) for area requires to.x - from.x fits i64  proven: the value is -3
the_corners_may_come_in_either_order 17:71 area(far, origin) for area requires to.y - from.y fits i64  proven: the value is -4
the_corners_may_come_in_either_order 17:71 area(far, origin) for area requires (to.x - from.x) * (to.y - from.y) fits i64  proven: the value is 12
```

`area` cannot know its points, so it passes each claim to its callers: `area requires ...`. Each call proves it with
the values it passes, so no check is left in the binary. In `overflow` the loop's sum is not proven, and the check
stays:

```output 03-the-ckc-tool/overflow flow
total 6:5 the count of for x in xs fits -9223372036854775808 to 9223372036854775807  proven: the value lies in 1 to 4 by a loop moves the count of for x in xs by 1 on each of at most 4 passes; the test for x in xs at 6:5
total 7:22 sum + x fits -9223372036854775808 to 9223372036854775807  checked at run time
overflow/Main.ck:7:22: warning[E0795]: `sum + x` may overflow `i64`, and the program crashes at run time if it does
```

## hir

`ckc hir` prints the project as the checker reads it: one line per module header and per item, with the sugar removed
and every grouping in parentheses. It starts with the project's environment, the module `config` the compiler makes:
the roster of the actors the config lists, which the Supervisor starts and serves, empty here.

```output 03-the-ckc-tool/square hir
mod config
impl Roster<Listed> { fn start() -> Unit { } fn serve() -> Bool { false } }
mod Main
record Point { x: Int, y: Int }
const origin: Point = Point { x: 0, y: 0 };
const far: Point = Point { x: 3, y: 4 };
fn area(from: Point, to: Point) -> Int { ((to.x - from.x) * (to.y - from.y)) }
fn main() -> Int { area(origin, far) }
test fn the_corners_may_come_in_either_order() -> Unit { Assert::that((area(far, origin) == 12)) }
mod Project
const name: String = "square";
const deps: List<String> = [];
```

`--spans` marks every node with the place in the source it comes from. `--symbols` prints one line per name with what
it resolved to, such as a field, a parameter or a function and the place it is declared.

## invariants and roundtrip

Two verbs check the compiler rather than your program. `ckc invariants` holds a project's HIR to the rules every
compiler test holds:

```output 03-the-ckc-tool/square invariants
invariants: square holds them all
```

`ckc roundtrip` parses a file and checks that the tree prints back to its exact bytes:

```output 03-the-ckc-tool/square/Main.ck roundtrip
roundtrip: square/Main.ck is exact
```

If either one fails on a program of yours, the compiler has a defect: report it with the program.

## ide

`ckc ide --path <dir>` serves the IDE for the project in `<dir>` on `127.0.0.1`, port 4610 unless `--port` names
another, and runs until you stop it. Open the address it prints in a browser: the page lists the project's files, edits
them, highlights with the lexer on every edit, runs the full compile on save and shows what the compiler knows of a
record or a function. It compiles the project with the compiler `ckc` is, as every other verb does. `--stdlib` comes from the launcher, as for every verb.
