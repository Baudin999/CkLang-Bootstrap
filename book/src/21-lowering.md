# Lowering

A program you write is text. The machine runs bytes. `ckc` gets from one to the other in five steps, and each step
has one job:

| Layer | Its job | What it shows |
|---|---|---|
| AST | what was written, nothing more | `ckc roundtrip` |
| HIR | what it means: the sugar gone, the names resolved, the types checked | `ckc hir`, `ckc hir --symbols` |
| MIR | what it does: control flow over typed values, and every optimisation | `ckc flow`, the proofs' claims about it; `ckc assembly`, what it did to the program |
| LIR | how the machine does it: registers, frames, the calling convention | `ckc memory`, the frames and layouts it chose; `ckc assembly`, the code it selected |
| Emitter | it prints | `ckc assembly` |

No verb prints the MIR or the LIR themselves. This chapter takes one program down through the layers and reads each step
in what its verb shows of the layer. Then it goes to the bottom, the Floor, where CkLang stops and the machine starts.
Every output below is what its verb prints, and the book's gate holds it to the program, so the chapter claims nothing
of the compiler that it does not show.

The program is `descent`. It has a record, a function of arithmetic, and a function whose body is a chain of tests:

```ck 21-lowering/descent/Main.ck
mod Main

// A point on a grid of whole numbers.
record Point { x: Int, y: Int }

// The area of the rectangle whose opposite corners are the two points.
fn area(from: Point, to: Point) -> Int = (to.x - from.x) * (to.y - from.y)

// Whether a point lies inside the rectangle from (0, 0) to (3, 4).
fn inside(p: Point) -> Bool = p.x >= 0 && p.x < 3 && p.y >= 0 && p.y < 4

// The rectangle is 3 wide and 4 high, and the point (2, 3) lies inside it.
// returns: 12
fn main() -> Int {
    let corner: Point = Point { x: 3, y: 4 };
    if inside(Point { x: 2, y: 3 }) { area(Point { x: 0, y: 0 }, corner) } else { 0 }
}
```

## Source to AST

The lexer and the parser read the text into the AST, the tree of what was written. It holds the text as written,
every comment and every space included, and nothing is decided in it yet. `ckc roundtrip` shows it: the tree prints
back to the exact bytes of the file.

```output 21-lowering/descent/Main.ck roundtrip
roundtrip: descent/Main.ck is exact
```

A tree that prints back to its source has dropped nothing, so every later layer starts from all of what you wrote.

## HIR: what it means

The HIR is the program desugared to the core forms of the language, with each name resolved and each type checked.
`ckc hir` prints it, one line per module header and per item:

```output 21-lowering/descent hir
mod config
impl Roster<Listed> { fn start() -> Unit { } fn serve() -> Bool { false } }
mod Main
record Point { x: Int, y: Int }
fn area(from: Point, to: Point) -> Int { ((to.x - from.x) * (to.y - from.y)) }
fn inside(p: Point) -> Bool { (if (if (if (p.x >= 0) { (p.x < 3) } else { false }) { (p.y >= 0) } else { false }) { (p.y < 4) } else { false }) }
fn main() -> Int { let corner: Point = Point { x: 3, y: 4 }; if inside(Point { x: 2, y: 3 }) { area(Point { x: 0, y: 0 }, corner) } else { 0 } }
mod Project
const name: String = "descent";
const deps: List<String> = [];
```

Read `inside`. You wrote `p.x >= 0 && p.x < 3 && ...`, and the HIR holds only `if`: `a && b` is `if a { b } else { false
}`, so `&&` is no form of its own below this layer. Every grouping is in parentheses, so the order the precedence ladder
of [The standard library](20-standard-library.md) chose is now written out and nothing is left to read twice.

Resolution gives each name written in the source the declaration it stands for, and `ckc hir --symbols` prints it.
`machine.cktest` is a compiler test, as [Testing](16-testing.md) shows. It pins three of the names of a small program:
the call `double` is the function declared at 7:4, the `p` is the parameter declared at 10:9, and the `y` after it is
the field of the record `p` has, declared at 4:24. It pins the HIR of `rise`, and what the proofs and the assembly
say of it, which the sections below read.

```ck 21-lowering/machine.cktest
# page: /project.ck
mod Project

const name: String = "machine";
const deps: List<String> = [];

# page: /Main.ck
mod Main

// A point on a grid of whole numbers.
record Point { x: Int, y: Int }

// A number added to itself.
fn double(n: Int) -> Int = n + n

// The height of a point, doubled.
fn rise(p: Point) -> Int = double(p.y)

// The point's height is 20, doubled 40, and 2 more is 42.
fn main() -> Int = rise(Point { x: 1, y: 20 }) + 2

# expected:
check clean
// The resolver gives each name the declaration it stands for: the call `double` the function at 7:4, the `p` the
// parameter at 10:9, and the `y` after it the field of the record `p` has.
hir --symbols Main.ck:10:28 double -> function double Main.ck:7:4
hir --symbols Main.ck:10:35 p -> parameter p Main.ck:10:9
hir --symbols Main.ck:10:37 y -> open field Point.y Main.ck:4:24
hir fn rise(p: Point) -> Int { double(p.y) }
// The proofs say what `double` requires of its callers, and `rise` passes it on to its own.
flow double requires n + n fits i64
flow rise 10:28 double(p.y) for double requires n + n fits i64  passed on to the callers of rise
// `main` proves the claim with 40, so no overflow test follows the add.
flow main 13:20 rise(Point { x: 1, y: 20 }) for rise requires n + n fits i64 in double  proven: the value is 40
no assembly jo .Lck_raise_IntegerOverflow
// Run as written, `main` calls `rise`, which calls `double`.
assembly main call "ck_Main.rise"
returns: 42
```

```output 21-lowering/machine.cktest test
ok    machine
tests: 1 passed, 0 failed
```

## MIR: what it does

The MIR is the program as control flow over typed values: blocks of statements that end in a jump, a branch or a
return, over locals that each hold one type. No frame offset and no address mode is in it. Two things happen to a
program here, and each is a pass of its own: the proofs read it, and the optimisations rewrite it.

### The proofs

Every operation that could fail at run time is a claim, and the proofs settle each one on the MIR. `ckc flow` prints
what they found of `descent`:

```output 21-lowering/descent flow
area 7:42 (to.x - from.x) * (to.y - from.y) fits -9223372036854775808 to 9223372036854775807  proven at every call
area 7:43 to.x - from.x fits -9223372036854775808 to 9223372036854775807  proven at every call
area 7:61 to.y - from.y fits -9223372036854775808 to 9223372036854775807  proven at every call
area requires to.x - from.x fits i64
area requires to.y - from.y fits i64
area requires (to.x - from.x) * (to.y - from.y) fits i64
main 16:39 area(Point { x: 0, y: 0 }, corner) for area requires to.x - from.x fits i64  proven: the value is 3
main 16:39 area(Point { x: 0, y: 0 }, corner) for area requires to.y - from.y fits i64  proven: the value is 4
main 16:39 area(Point { x: 0, y: 0 }, corner) for area requires (to.x - from.x) * (to.y - from.y) fits i64  proven: the value is 12
```

`area` cannot know its points, so each of its claims is `proven at every call`: it requires of its callers that the
subtractions and the product fit an `i64`, and the call in `main` proves each with the values it passes, 3, 4 and 12.
A claim proven is a check that is not in the binary. [Proofs and bounds](15-proofs-and-bounds.md) says how.

### The passes

A pass takes the MIR of the whole program and answers the MIR of the whole program. `machine.cktest` compiles without
them, as a compiler test does unless it asks for them, so `main` calls `rise` and `rise` calls `double`:

```output 21-lowering/machine.cktest assembly main
	.type "ck_Main.main", @function
"ck_Main.main":
	push %rbx
	push %rbp
	push %r12
	sub $16, %rsp
".Lck_Main.main_entry":
".Lck_Main.main_block0":
	movq $1, 0(%rsp)
	movq $20, 8(%rsp)
	lea 0(%rsp), %rbx
	mov %rbx, %rdi
	call "ck_Main.rise"
	mov %rax, %rbp
".Lck_Main.main_block1":
	mov %rbp, %r12
	add $2, %r12
	mov %r12, %rax
".Lck_Main.main_return1":
	add $16, %rsp
	pop %r12
	pop %rbp
	pop %rbx
	ret
	.size "ck_Main.main", .-"ck_Main.main"
```

`inlined.cktest` is the same program with `# optimised`, which compiles it as `ckc build` does:

```ck 21-lowering/inlined.cktest
# optimised

# page: /project.ck
mod Project

const name: String = "inlined";
const deps: List<String> = [];

# page: /Main.ck
mod Main

// A point on a grid of whole numbers.
record Point { x: Int, y: Int }

// A number added to itself.
fn double(n: Int) -> Int = n + n

// The height of a point, doubled.
fn rise(p: Point) -> Int = double(p.y)

// The point's height is 20, doubled 40, and 2 more is 42.
fn main() -> Int = rise(Point { x: 1, y: 20 }) + 2

# expected:
check clean
// The inlining pass copied `rise` and `double` into main, which no longer calls either.
no assembly main call "ck_Main.rise"
no assembly main call "ck_Main.double"
returns: 42
```

```output 21-lowering/inlined.cktest test
ok    inlined
tests: 1 passed, 0 failed
```

Inlining did it, a pass of its own. It copied the body of `rise` into `main`, and the body of `double` into that,
because each is called once in the whole program. A pass after it cuts the program to the functions a run from `main`
still reaches, so `rise` and `double` leave the binary, and the verb says so when you ask for one:

```output 21-lowering/inlined.cktest assembly rise
ckc: error[E0981]: the binary of inlined holds no code for `rise`: it is inlined into its callers, no run from main reaches it, or the project does not declare it
```

What is left is `main` alone:

```output 21-lowering/inlined.cktest assembly main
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
	movq $1, 0(%rsp)
	movq $20, 8(%rsp)
	lea 0(%rsp), %rbp
	mov %rbp, %r14
	jmp ".Lck_Main.main_block2"
".Lck_Main.main_block1":
	mov %r12, %r13
	add $2, %r13
	mov %r13, %rax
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
	movq 8(%r14), %r15
	mov %r15, %rbx
	jmp ".Lck_Main.main_block4"
".Lck_Main.main_block3":
	mov 16(%rsp), %r12
	jmp ".Lck_Main.main_block1"
".Lck_Main.main_block4":
	mov %rbx, %rax
	add %rbx, %rax
	mov %rax, 24(%rsp)
	mov 24(%rsp), %rax
	mov %rax, 16(%rsp)
	jmp ".Lck_Main.main_block3"
	.size "ck_Main.main", .-"ck_Main.main"
```

## LIR: how the machine does it

The LIR is where the machine begins: virtual registers, instruction selection, register allocation, frame layout and
the calling convention. The limits of the target belong here and nowhere before, so nothing above this layer knows how
many registers there are.

### The calling convention

Read `rise` and `double` of `machine.cktest`:

```output 21-lowering/machine.cktest assembly rise
	.type "ck_Main.rise", @function
"ck_Main.rise":
	push %rbx
	push %rbp
	push %r12
	mov %rdi, %rbx
".Lck_Main.rise_entry":
".Lck_Main.rise_block0":
	movq 8(%rbx), %rbp
	mov %rbp, %rdi
	call "ck_Main.double"
	mov %rax, %r12
".Lck_Main.rise_block1":
	mov %r12, %rax
".Lck_Main.rise_return1":
	pop %r12
	pop %rbp
	pop %rbx
	ret
	.size "ck_Main.rise", .-"ck_Main.rise"
```

```output 21-lowering/machine.cktest assembly double
	.type "ck_Main.double", @function
"ck_Main.double":
	push %rbx
	push %rbp
	mov %rdi, %rbx
".Lck_Main.double_entry":
".Lck_Main.double_block0":
	mov %rbx, %rbp
	add %rbx, %rbp
	mov %rbp, %rax
".Lck_Main.double_return0":
	pop %rbp
	pop %rbx
	ret
	.size "ck_Main.double", .-"ck_Main.double"
```

A call passes its first word in `%rdi`, and the callee answers in `%rax`. `rise` takes a `Point`, which is more than a
word, so the caller passes its address and `rise` reads the field it wants through it. A function saves each register
it uses, with a `push` at its start and a `pop` at its end, so the registers a function takes are part of what a call
to it costs on the stack. `ckc memory` counts them:

```output 21-lowering/machine.cktest memory rise
fn rise   0 bytes, align 1

  register  rise_p  address    0

calls     56 bytes

  fn rise        32
  fn double      24
```

`fn rise 32` is its three pushes, 24 bytes, and its return address, 8. `fn double 24` is two pushes and a return
address. The frame of `rise` takes no byte of its own: its only local, `p`, lives in a register for the whole function,
so the table lists it as `register`.

### Registers and frames

A slot lives in a register or in the frame. A slot in a register takes no byte of the frame, which is why `ckc memory`
writes `register` where it would write an offset. The `memory` of a project is the program as `ckc build` compiles it,
inlining included, so the frame of `main` in `descent` holds the locals and temporaries of the functions inlined into it
as well as its own, and shows both kinds of slot:

```output 21-lowering/descent memory main
fn main   96 bytes, align 8

  @0        main_corner  Point         16
  @16       temporary    Point         16  from Main.ck:16:15
  @32       temporary    Bool           8  from Main.ck:16:8
  @40       temporary    Point         16  from Main.ck:16:44
  @56       temporary    address        8  from Main.ck:16:39
  @64       temporary    address        8  from Main.ck:16:39
  @72       temporary    Int as i64     8  from Main.ck:7:43
  @80       temporary    Int as i64     8  from Main.ck:7:61
  @88       temporary    Int as i64     8  from Main.ck:7:42
  register  main_p       address        0
  register  main_from    address        0
  register  main_to      address        0

calls     152 bytes

  fn main      152
```

The `Point` `corner`, the two `Point`s passed to the calls and the temporaries lie in the frame at their offsets. The
parameters of the functions inlined into `main` are addresses held in registers, so they take no byte.

### Layout

The sizes, alignments, offsets and strides of every type, and of every function's frame, come from one place, the
`layout` of the compiler. A record's table:

```output 21-lowering/descent memory Point
Point     16 bytes, align 8

  @0  x  Int as i64    8
  @8  y  Int as i64    8
```

`y` is at offset 8. In `rise`, the instruction that reads `p.y` is `movq 8(%rbx), %rbp`: the 8 is the offset of the
table, and `%rbx` holds the address of the `Point`. [Memory](14-memory.md) shows every kind of value laid out.

## The emitter prints

The last layer prints the program as the assembly `ckc assembly` shows above, the whole program or one function.

## The Floor

Below the layers, a program of CkLang has to bottom out in something that is not CkLang. The Floor is where it does.
A leaf is a function the Floor declares with no body, and the compiler lowers each to the machine itself. An arithmetic
leaf stands for one instruction, with the test of its answer the lowering puts before or after it unless the proofs
settled it. A leaf of the kernel stands for one syscall. A program names no leaf: only the stdlib does, above them, in
CkLang.

A program that names one is refused:

```ck 21-lowering/no_leaf/Main.ck
mod Main

// A program names no leaf of the Floor: only the stdlib reaches that far down.
// refuses: E0302: 5, 20
fn main() -> Int = Floor::iadd(40, 2)
```

```output 21-lowering/no_leaf check
no_leaf/Main.ck:5:20: error[E0302]: cannot find module or effect `Floor`
```

### Leaves for instructions

`Floor.ckh` declares the leaf that adds two integers:

```ck 21-lowering/Floor.ckh#iadd
fn iadd(a: T, b: T) where T is i8 or i16 or i32 or i64 or u8 or byte or u16 or u32 or u64 -> T
```

It is for every integer type at once. The stdlib calls it where an operator needs it: the `+` of an `Int`, an `i64`, is
this impl in `Prelude.ck`, whose body is the leaf:

```ck 21-lowering/Prelude.ck#add
impl Add<i64, i64, i64> { fn add(a: i64, b: i64) -> i64 = Floor::iadd(a, b) }
```

A compiler test can stand in for a unit of the stdlib, so `leaf.cktest` replaces the provider of `Clock` with one whose
body is the leaf, on two constants:

```ck 21-lowering/leaf.cktest
# page: /project.ck
mod Project

const name: String = "leaf";
const deps: List<String> = [];

# page: /Main.ck
mod Main

// The clock answers a time, which the provider below makes of two numbers.
fn main() effect Clock -> Int = Clock::now()

# page: /stdlib/MonotonicClock.ck
mod MonotonicClock provides Clock

// A clock whose time is 40 and 2 added by the Floor's one leaf for the addition of integers.
fn now() -> Int = Floor::iadd(40, 2)

fn sleepUntil(at: Int) -> Unit {}

# expected:
check clean
returns: 42
```

```output 21-lowering/leaf.cktest test
ok    leaf
tests: 1 passed, 0 failed
```

The leaf is the one instruction:

```output 21-lowering/leaf.cktest assembly now
	.type "ck.MonotonicClock.now", @function
"ck.MonotonicClock.now":
	push %rbx
".Lck.MonotonicClock.now_entry":
".Lck.MonotonicClock.now_block0":
	mov $40, %rbx
	add $2, %rbx
	mov %rbx, %rax
".Lck.MonotonicClock.now_return0":
	pop %rbx
	ret
	.size "ck.MonotonicClock.now", .-"ck.MonotonicClock.now"
```

`add $2, %rbx` is the whole of `Floor::iadd(40, 2)`: the constants are known, so nothing can overflow and no test is
left. The `n + n` of `double` in `machine.cktest` is the same leaf. Its assembly above holds `add %rbx, %rbp` and no
test after it, because the proofs settled it at the call: `rise` passes the claim on to its callers, and `main` proves
it with the value 40.

```output 21-lowering/machine.cktest flow
main 13:20 rise(Point { x: 1, y: 20 }) + 2 fits -9223372036854775808 to 9223372036854775807  proven: the value is 42
double 7:28 n + n fits -9223372036854775808 to 9223372036854775807  proven at every call
rise requires n + n fits i64 in double
double requires n + n fits i64
rise 10:28 double(p.y) for double requires n + n fits i64  passed on to the callers of rise
main 13:20 rise(Point { x: 1, y: 20 }) for rise requires n + n fits i64 in double  proven: the value is 40
```

When the proofs cannot settle the claim, the test stays. In `unproven.cktest` the operand of `double` is the time the
clock reads, which no proof can know, so the add is followed by a jump to the raise of an overflow, and `ckc check`
warns of it:

```ck 21-lowering/unproven.cktest
# page: /project.ck
mod Project

const name: String = "unproven";
const deps: List<String> = [];

# page: /Main.ck
mod Main

// A number added to itself.
fn double(n: Int) -> Int = n + n

// The clock's time is a number the proofs cannot know, so they cannot know that its double fits an Int.
fn main() effect Clock -> Int = if double(Clock::now()) > 0 { 1 } else { 0 }

# expected:
// The claim is not settled, the program is held to a warning for it, and the check stays in the run.
check clean
flow double 4:28 n + n fits -9223372036854775808 to 9223372036854775807  checked at run time
// Unproven, the add is followed by a jump to the raise of an overflow. `machine.cktest` pins that none follows when the
// proofs settled it.
assembly jo .Lck_raise_IntegerOverflow
returns: 1

# warnings
E0795: 7, 36
```

```output 21-lowering/unproven.cktest test
ok    unproven
tests: 1 passed, 0 failed
```

### Leaves for the kernel

A leaf of the kernel stands for one of Linux's syscalls. The Floor numbers it as Linux on x86-64 numbers it, after its
name, and declares the types the kernel is passed:

```ck 21-lowering/Floor.ckh#kernel_types
newtype Descriptor = Int
newtype KernelPath { terminated: true } = String<size: 64>
```

```ck 21-lowering/Floor.ckh#kernel
fn read { syscall: 0 } (d: Descriptor, mut into: List<byte, size: n>) -> Int or Errno
fn write { syscall: 1 } (d: Descriptor, bytes: List<byte, size: n>) -> Int or Errno
fn open { syscall: 2 } (path: KernelPath, flags: Int, mode: Int) -> Descriptor or Errno
fn close { syscall: 3 } (d: Descriptor) -> Unit or Errno
```

The compiler knows no syscall by name. One lowering turns any of these leaves into a call of the crt's `ck_syscall`
after the leaf's number, and it passes each value as the leaf's declaration says it must. A value in a word goes as it
is. A record goes by its address. A list of bytes goes by its address and the count of its filled slots, or, when the
leaf takes it `mut`, by the address of its first empty slot and the count of its free slots, which the kernel writes.
A `KernelPath`, a string the kernel reads to a 0 byte, goes by the address of a copy of its bytes ended by one. The
compiler computes every address and every count, from the types and from the list.

`kernel.cktest` shows it with the real kernel. It writes `hello` to a file and reads the file back into a list of 16
slots. The 5 it returns can only be right if the kernel found the file by its path, read the 5 bytes the list held
and wrote the 5 bytes into the free slots it was given:

```ck 21-lowering/kernel.cktest
# page: /project.ck
mod Project

const name: String = "kernel";
const deps: List<String> = [];

# page: /Main.ck
mod Main

// Writes the 5 bytes of "hello" to a file named by a path, reads the file back into a list of 16 slots, and answers how
// many bytes it read. The run is the real one, over Linux, in a directory of its own.
fn main() effect File -> Int {
    let text: List<byte, size: 16> = [104, 101, 108, 108, 111];
    let mut back: List<byte, size: 16> = [];
    match File::write("note.txt", text) {
    | Unit => {}
    | NotFound => {}
    | NoAccess => {}
    }
    match File::read("note.txt", back) {
    | count: Int => count
    | NotFound => 0
    | NoAccess => 0
    | FileTooLarge => 0
    }
}

# expected:
check clean
// The kernel got the path's bytes ended by a 0 byte, and each list by its address and its count of slots, or the
// count it read could not be 5.
returns: 5
// Each leaf of the kernel is the one `ck_syscall` call of the crt, after the number of its syscall: `open` is 2.
assembly mov $2, %rdi
assembly call "ck_syscall"
```

```output 21-lowering/kernel.cktest test
ok    kernel
tests: 1 passed, 0 failed
```

`open` is syscall 2, and `clock_gettime` is 228. The lowering is the same for both, and only the number differs:

```ck 21-lowering/clock.cktest
# page: /project.ck
mod Project

const name: String = "clock";
const deps: List<String> = [];

# page: /Main.ck
mod Main

// The time on the monotonic clock since boot is more than 0 nanoseconds.
fn main() effect Clock -> Int = if Clock::now() > 0 { 1 } else { 0 }

# expected:
check clean
// `clock_gettime`, which the Floor numbers 228, makes the same call to the crt that `open` made, with another number.
assembly mov $228, %rdi
assembly call "ck_syscall"
returns: 1
```

```output 21-lowering/clock.cktest test
ok    clock
tests: 1 passed, 0 failed
```

### A provider over the leaves

Everything between a program and these leaves is CkLang. `File::size` of the standard library is the provider
`LinuxDisk` at work. It opens the path, asks the kernel whether the descriptor is a directory, seeks to the end of the
file for its size, closes the descriptor, and answers the kernel's errors in the union the effect declares:

```ck 21-lowering/LinuxDisk.ck#size
fn File::size(path: String) -> Int or NotFound or NoAccess {
   match Floor::open(path::<KernelPath>, read_only, 0) {
   | d: Descriptor => {
      let answer: Int or NotFound = if isDirectory(d) { NotFound } else { sizeOf(d) };
      closed(d);
      answer::<Int or NotFound or NoAccess>
   }
   | e: Errno => refusal("open", e)::<Int or NotFound or NoAccess>
   }
}
```

The helpers it calls are each one leaf, matched, and a kernel failure that no error of the effect names is the machine
failing under the program, which crashes it:

```ck 21-lowering/LinuxDisk.ck#helpers
// `d` closed; a close the kernel fails crashes the program.
fn closed(d: Descriptor) -> Unit {
   match Floor::close(d) {
   | Unit => {}
   | e: Errno => MachineFailure::crashed("close", e)
   }
}

// Whether `d` is a directory, which a read into no free slot tells: the kernel refuses it with EISDIR.
fn isDirectory(d: Descriptor) -> Bool {
   let mut full: List<byte, size: 1> = [0];
   match Floor::read(d, full) {
   | Int => false
   | e: Errno => {
      if e.number != is_directory {
         MachineFailure::crashed("read", e);
      }
      true
   }
   }
}

// The bytes of the file `d`, which its end lies at; it moves `d` there.
fn sizeOf(d: Descriptor) -> Int {
   match Floor::lseek(d, 0, from_end) {
   | at: Int => at
   | e: Errno => {
      MachineFailure::crashed("lseek", e);
      0
   }
   }
}
```

The provider holds no state: each call opens what it works on and closes it again. A test's run calls the mock the
same file holds instead, so no test touches the disk, as [The standard library](20-standard-library.md) shows.
