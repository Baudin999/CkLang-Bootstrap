# 14. The floor

> **Status: DELIVERED throughout.** Every signature in this chapter is copied
> from `tests/corpus/stdlib/Floor.ckh`, this repo's oracle floor — which is
> identical to the sibling repo's `CkLang:src/cklang/stdlib/Floor.ckh` but for
> two rows added here first, `lseek` and `imul_mod`, and the V5 section comments
> that name each integer refusal (verified with `diff`). It is part of the
> closure every `--stdlib` build compiles, so if a row here were wrong, the
> stdlib would not check.

At the bottom of the language there is a module called `Floor`, and it is the
only place in the entire system that may name a machine instruction.

**The floor depends on nothing.** Every tier above it — the prelude's operator
impls, the byte engines, the actor substrate, the standard library, your program
— reaches the machine only by calling a `Floor` function.

---

## What a floor function looks like

The header declares the signature. The implementation is one line:

```ck
fn iadd<T>(a: T, b: T) -> T = intrinsic.iadd(a, b)
```

`= intrinsic.<opcode>(args)` is the floor seam, and it is a grammar production
of its own — one that appears in exactly one file. **Nothing outside `Floor.ck`
may write it.**

Each row is a pure 1:1 machine emission: one CkLang call, one machine
instruction, emitted verbatim. There is no optimization layer inside the floor
and nothing that expands to two instructions.

The closed set of opcodes is pinned by an architecture test — a new one is a
deliberate edit in two places, not something that accumulates.

---

## The scalar leaves

The floor declares the machine's own types, as opaque leaf `newtype`s whose
attributes *are* the ISA facts:

```ck
newtype i8   { size:  8, signed: true,  float: false }
newtype u64  { size: 64, signed: false, float: false }
newtype f32  { size: 32, signed: false, float: true  }
newtype Bool { size:  8, signed: false, float: false }
newtype bit  { size:  1, signed: false, float: false }
newtype byte { size:  8, signed: false, float: false }
newtype Char { size: 32, signed: false, float: false }
```

Plus the floor-facing types:

```ck
type    usize      = u64
record  Region     { offset: usize, size: usize }
newtype Address    = usize
newtype TickHandle = usize
```

---

## The roster

### Integer arithmetic — signedness-agnostic

```ck
fn iadd<T>(a: T, b: T) -> T where T is i8 or i16 or i32 or i64 or u8 or byte or u16 or u32 or u64
fn isub<T>(a: T, b: T) -> T where …
fn imul<T>(a: T, b: T) -> T where …
fn imul_mod<T>(a: T, b: T) -> T where …
fn ineg<T>(a: T) -> T       where …
```

Add, subtract, multiply and negate are sign-blind on two's-complement words, so
one leaf serves both families. *(DELIVERED — cells
`an_int_sum_past_the_word_raises_at_run_time`,
`a_signed_byte_sum_past_the_byte_raises` and
`an_unsigned_word_product_past_the_word_raises`.)* An answer the type does
not hold raises `IntegerBound::Overflow`: the lowering tests the operands
before the one instruction, reading the overflow flag of the signedness the
type has. `imul_mod` is the product modulo 2^size, a different operation with
its own name, and it refuses nothing (cell
`a_modular_product_is_spelled_by_name`).

### Divide and remainder — the signedness split

```ck
fn sdiv<T>(a: T, b: T) -> T where T is i8 or i16 or i32 or i64
fn udiv<T>(a: T, b: T) -> T where T is u8 or byte or u16 or u32 or u64
fn srem<T>(a: T, b: T) -> T where T is i8 or i16 or i32 or i64
fn urem<T>(a: T, b: T) -> T where T is u8 or byte or u16 or u32 or u64
```

This is where signed and unsigned genuinely differ, so this is where two leaves
exist. The split is visible in the `where` clauses rather than hidden in a tag
the backend reads. *(DELIVERED — cells `a_division_by_zero_is_trappable` and
`int_min_divided_by_minus_one_raises`.)* A zero divisor raises
`IntegerBound::DivideByZero` from every one of the four, and the signed
`MIN / -1` raises `IntegerBound::Overflow`.

### Comparison

`ieq` / `ine` are sign-blind. Ordering splits: `slt sle sgt sge` for the signed
family, `ult ule ugt uge` for the unsigned. The unsigned family also accepts
`Bool` and `bit` — `false < true`, `0 < 1` as unsigned words — a type-acceptance
widening of the same leaf, never a new opcode.

### Bitwise and shifts

`band bor bxor bnot ishl` are sign-blind and include `bit`. Right shift is the
split: `sshr` for signed, `ushr` for unsigned. *(DELIVERED — cells
`a_shift_past_the_width_raises`, `an_arithmetic_right_shift_past_the_width_raises`,
`a_logical_right_shift_past_the_width_raises` and
`a_negative_shift_amount_raises`.)* A shift amount outside `0..size`, read
unsigned so a negative one is outside too, raises
`IntegerBound::ShiftPastWidth`; the machine would mask it to another shift.

### Width coercion — three leaves, and the names say why

```ck
fn ireduce<From, To>(x: From) -> To    // narrowing
fn sextend<From, To>(x: From) -> To    // sign-extending widening
fn uextend<From, To>(x: From) -> To    // zero-extending widening
```

Widening a signed value and widening an unsigned value are different
instructions and different meanings, so they are different names. There is no
`convert` that decides which you meant. *(DELIVERED — cells
`a_run_time_narrowing_past_the_byte_raises` and
`a_negative_word_into_an_unsigned_word_raises`.)* Each carries the value, and a
value the target does not hold raises `IntegerBound::Overflow`: `ireduce`
never keeps the low bits of a number that does not fit.

### Floats

`fadd fsub fmul fdiv fneg`, and `feq fne flt fle fgt fge`, over `f8 f16 f32 f64`.

Cross-class conversion has exactly one leaf, going one direction:

```ck
fn fcvt_from_sint<To, From>(x: From) -> To
   where From is i8 or i16 or i32 or i64 and To is f8 or f16 or f32 or f64
```

Signed integer to float. Float to integer is not there, because it is not
lossless and Law 4 has no room for a lossy leaf.

### Memory

```ck
fn address_at(base: Region, offset: usize) -> Address
fn load<T>(at: Address) -> T
fn store<T>(at: Address, value: T) -> Unit
```

Polymorphic over any value type — no `where` clause, because there is nothing to
constrain: a load is a load.

### Control

```ck
fn call_indirect(f: Address) -> Unit
```

The indirect call, under this leaf's own signature: one callee word, no operands
past it, `Unit` result. A `() -> ()` callee and nothing else. The compiler
refuses a bare integer here *(cell `call_indirect_refuses_a_bare_integer`)*.

### Syscalls

```ck
fn mmap(bytes: usize) -> usize
fn munmap(base: usize, bytes: usize) -> Unit
fn read_bytes(fd: i64, buf: Region, len: i64) -> i64
fn write_bytes(fd: i64, buf: Region, len: i64) -> Unit
fn openat(dirfd: i64, path: String, flags: i64, mode: i64) -> i64
fn close(fd: i64) -> i64
fn lseek(fd: i64, offset: i64, whence: i64) -> i64
fn clock_gettime(clock_id: i64, out: Region) -> i64
fn nanosleep(req: Region, rem: i64) -> i64
```

And the socket family:

```ck
fn socket(domain: i64, stype: i64, protocol: i64) -> i64
fn bind(fd: i64, addr: Region, addrlen: i64) -> i64
fn connect(fd: i64, addr: Region, addrlen: i64) -> i64
fn listen(fd: i64, backlog: i64) -> i64
fn accept4(fd: i64, addr: Region, addrlen: Region, flags: i64) -> i64
fn getsockname(fd: i64, addr: Region, addrlen: Region) -> i64
fn setsockopt(fd: i64, level: i64, optname: i64, optval: Region, optlen: i64) -> i64
fn sendto(fd: i64, buf: Region, len: i64, flags: i64, addr: Region, addrlen: i64) -> i64
fn recvfrom(fd: i64, buf: Region, len: i64, flags: i64, addr: Region, addrlen: Region) -> i64
```

Every buffer is a `Region` the caller already owns. Nothing here allocates.

The per-OS syscall number lives in one table in the code generator, never in
this file — so the floor is the *shape* of the call and the table is the
platform.

### The one non-1:1 grain

```ck
fn tick(handler: Fn(Region, Int) -> Int, cell: Region, id: Int, interval: i64) -> TickHandle
```

The recurring tick is the single sanctioned exception to "one call, one
instruction," and it is called out as such in the header rather than blending
in. See [chapter 9](09-actors.md).

---

## Above the floor: the standard library

Everything else is written in CkLang, over these leaves. Nothing above the floor
is `= intrinsic`.

This repo's oracle standard library (`tests/corpus/stdlib`) holds **44 units**:

```
Actor         Alloc          Arena   Assert       AssertActor  BootEntry
Bootstrap     Bounds         Bytes   Clock        Config       Console
Floor         Grammar        Http    List         LiteralDSL   Log
Mailbox       Mem            Meta    Net          Operators    Panic
Prelude       Program        Ring    RouteParser  Slots        Stdio
StdioConsole  StdoutLog      String  Supervisor   Tcp          Tensor
Test          TestBootstrap  Tick    Time         Types        Udp
Verdict       Wayward
```

The tiers, and what each owns:

| module | what it is |
|---|---|
| `Floor` | the machine, 1:1 |
| `Prelude` | operator traits and their impls — every `+`, one line, one leaf |
| `Types` | the type roster: aliases, `String`/`List`/`Map`/`Set`, `Option`, the `Error` tier |
| `Operators` | the operator table — fixity, precedence, trait, body |
| `Bytes`, `List` | byte and sequence engines in pure CkLang, including the `Collection` impls |
| `Slots`, `Ring`, `Mailbox` | one `receive`'s mailbox, and the FIFO cursor structure beside it |
| `Supervisor`, `Actor` | the registry and router; the lifecycle traits, `ActorId`, `ActorRef<T>` |
| `Bounds` | `while<N>`'s runtime enforcement — `exceeded()` raises |
| `Panic` | the raise transport |
| `Assert`, `Verdict`, `AssertActor`, `Test`, `TestBootstrap` | the test floor and its verdict aggregator |
| `Meta`, `Log`, `StdoutLog` | the observability wire format and its sinks |
| `Stdio`, `Console`, `StdioConsole` | the console: fd 0/1/2 direct, the effect over it, and its provider — see below |
| `Time`, `Tick`, `Clock` | the wall clock (nanoseconds, one clock) and the recurring tick |
| `Mem` | typed access to memory: `read`/`write`/`address` at a byte offset in a `Region`, over three `Floor` leaves. Depends on `Floor` and nothing else — which is the point, since it is what a unit that may not depend on `Alloc` uses instead |
| `Alloc`, `Arena` | the allocation tier — see below |
| `Net`, `Tcp`, `Udp`, `Http`, `RouteParser` | the network stack |
| `String` | the `List<Char>` -> `String` half of the character surface: `from_chars`, UTF-8 through `Show<Char>`, one written-out bound. The view half does not exist ([chapter 3](03-types.md)) |
| `Grammar.ckx`, `LiteralDSL` | the grammar and the literal DSL ([chapter 15](15-grammar.md)) |
| `Config` | `record Config`, the schema a project's `config` block is checked against ([chapter 2](02-programs.md#the-two-roots)) |

Three properties hold across the units this book cites, and each is stated in
the module that owns it:

- **Nothing acquires memory at run time for scratch.** Where a unit needs
  working space — a `timespec`, a wire staging buffer — that region is a
  **parameter**, owned and placed by the caller. The exception is a value that
  IS a region: `++` mmaps the string it returns (below), and `String::from_chars`
  mmaps the one it builds. Those are the returned value's storage, not scratch,
  and they are the reason `Alloc` is still here.
- **Nothing holds a runtime cursor.** Walks are `fn rec<N>` with declared depth
  bounds.
- **A module grows by demand, never speculatively.** `Meta` ships the events its
  closure actually emits; the rest enter with the first page that emits one.

---

## The console

Two of those leaves — `write_bytes` and `read_bytes` — are the whole of standard
input and output. `Stdio` is what they look like once they are a library, and
the shape of a console program is this: **DELIVERED**.

```ck
mod Main

fn main() -> Int effect Console {
   let region = Alloc::os_acquire(4096::usize);
   let ctl    = Alloc::slice(region, 0::usize, 40::usize);
   let buf    = Alloc::slice(region, 64::usize, 256::usize);
   let out    = Alloc::slice(region, 320::usize, 256::usize);

   Console::line("what is your name?"::String);

   Stdio::prepare(ctl, 256, 64);
   Console::read_line(ctl, buf, out);
   let n = Stdio::last_len(ctl);

   Stdio::out("hello, "::String);
   Stdio::write_region(1::i64, out, match n > 0 { true -> n  false -> 0 });
   Stdio::newline(1::i64);

   Alloc::os_release(region);
   match n > 0 { true -> 0  false -> 1 }
}
```

```
$ src/rust/target/bootstrap/ckc sizes docs/examples/console --stdlib tests/corpus/stdlib
docs/examples/console/Main.ck
  fn main                       72 B (frame slots + body allocations)
```

Four things in that program are not decoration, and each is a law showing
through.

**The three regions are the caller's.** Nothing in `Stdio` allocates. That is
not thrift — `Alloc` is condemned scaffolding (the next section), and the
self-hosted standard library does not have it at all, so a console resting on it
would not port. The visible price is paid twice: `Stdio::line` is **two** writes
rather than one, because a single write would need `s ++ "\n"` and `++` mmaps a
fresh region per call; and integers render through `Stdio::int_into(scratch, n)`
rather than `Prelude::show_i64`, which mmaps twice and releases one of them.

**End of input is `-1`, and it could not have been anything else.** `String` is
structurally non-empty ([chapter 3](03-types.md)), so a reader cannot say "the
input is over" by returning `""` — that value does not exist, and if it did it
would collide with an empty line. An `Option` is out for a different reason
than this chapter used to give — union match does lower ([chapter
5](05-control.md)); what is unbuilt is the PAYLOAD union's frame, so
`Option<T>` is `lower: PayloadLayout` (cell `list_fn_at`). What is left is an
`Int` sentinel. Cell:
`tests/capability/stdio_read_line_reports_end_of_input`.

**The length comes back through `ctl`, not through the call.** `Console::read_line`
returns `Unit` and writes the count into a region the caller owns. That shape
was forced: until 2026-09-29 binding an effect operation's *result* gave the
frame a slot the size walk could not resolve, and the entry was refused at the
`E0760` door. The gap is closed. An operation's result has the type the
operation declares, so `let n = Meter::reading(40);` binds an `Int`
(**DELIVERED**, cells `an_unannotated_let_takes_an_int_operations_declared_type`,
`an_unannotated_let_takes_a_bool_operations_declared_type` and
`an_unannotated_let_takes_a_size_bounded_operations_declared_type`). `read_line`
keeps its region contract until someone changes the effect. Cell:
`console_effect_reports_its_length_through_the_control_block`.

**One `read`(2) is not one line.** A terminal hands over a line per call; a pipe
hands over the whole input in one. `Stdio` refills its chunk only when the cursor
has spent the last one, so one `read_line` consumes one line either way — which
is what lets a console-reading program be gated by a scripted test with no
terminal anywhere. `Stdio::script` is that idea named: it declares a buffer
already full and never refillable, so the scanner walks a multi-line chunk and
then reports end of input with no descriptor touched. Cells:
`stdio_read_line_splits_one_buffered_chunk` and
`stdio_read_line_queues_the_rest_of_an_over_long_line` — the second because a
line longer than `out` is **cut and queued**, never dropped.

`Console` is the effect and `Stdio` the direct call; `StdioConsole` is the
provider between them. Reach for the effect when the sink should be selectable
per environment (`config.{env}.ck`, as `tests/corpus_test_run/config_di` does it
for `Log`), and for `Stdio` when it should not.

Two things this does **not** deliver, said plainly:

- **The bundled test mock is declared, not dispatched to.** An `effect`'s `test`
  block is part of its contract, so `Console` has one; but a `test fn` calling
  `Console::line` reaches `StdioConsole` and the bytes land on fd 1. `Log`
  behaves identically at that position. Capturing a console under test is a
  second provider bound in `config.test.ck`, which works today. **DESIGNED.**
- **No gate in this repo feeds a program real bytes on fd 0.**
  `scripts/test-corpus-test-run.sh` runs every app with stdin closed, so
  `tests/corpus_test_run/console_io` proves the descriptor path at one position —
  end of input — and covers the rest through `Stdio::script`. Feeding a live
  descriptor needs a `stdin:` key in `run.md`; `ckc run --interactive` already
  exists on the driver side. **DESIGNED.**

Raw single keypresses are not here either, and will not be: that needs `termios`,
and the floor does not have it.

---

## Two standard libraries

`Alloc` and `Arena` in that roster should stop you, because Law 1 names
allocation among the things that do not exist. Both facts are true, and the
reason is the one thing about this repo you have to hold in your head:

**There are two standard libraries, and they are not versions of each other.**

| | `tests/corpus/stdlib` (here) | `CkLang:src/cklang/stdlib` (sibling) |
|---|---|---|
| units | 44 | 20 |
| whose oracle | **this repo's** — what `ckc` is proven against | the self-hosted compiler's |
| `Alloc` / `Arena` | present | **excised** |
| `Config` (the `config` block's schema) | present | absent |
| `Http` / `Net` / `Tcp` / `Udp` / `Tensor` | present | absent |
| `Collection` impls (`len`) | present | not yet ported |
| `Types.ck` | 618 lines | 158 lines |
| `Prelude.ck` | 769 lines | 488 lines |

`Floor.ckh` is identical between them but for `lseek` and `imul_mod`, which
this repo gained first and the sibling gains with the next pin, since the
pinned `ckc` there knows neither opcode, and for the V5 section comments that
name the integer refusals. Verified with `diff`, and it is the reason this
chapter can be read against either, those two rows aside. The floor is the
contract; everything above it is a tree under construction.

The self-hosted library is the smaller one *on purpose*. The tier it excised —
including the engines behind `Alloc` and `Arena` — "acquired regions at run
time," which is exactly the condemned shape Law 1 forbids. So the direction of
travel is: the sibling repo's standard library is what the language is becoming,
and this repo's is what the bootstrap compiler is currently *proven against*.

This book is gated here, so where a claim depends on which library is loaded,
the chapter says which one. Chapter 3's `Collection::len` is the live example.

---

## What this repo is for

Everything in this chapter serves one goal, stated in `CLAUDE.md` §1:

> `ckc` exists to compile `ckc.ck` — the self-hosted compiler — into existence.
> **Rust dies the day `ckc.ck` compiles itself against the full oracle.**

The floor is the last thing that will still be Rust-shaped when that happens,
because a 1:1 machine emission has to bottom out in something. Everything above
it is already CkLang.
---

**Next:** [Grammar](15-grammar.md)
