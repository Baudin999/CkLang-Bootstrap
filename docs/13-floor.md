# 13. The floor

> **Status: DELIVERED throughout.** Every signature in this chapter is copied
> from `tests/corpus/stdlib/Floor.ckh`, this repo's oracle floor — which is
> **byte-identical** to the sibling repo's `CkLang:src/cklang/stdlib/Floor.ckh`
> (verified). It is part of the closure every `--stdlib` build compiles, so if a
> row here were wrong, the stdlib would not check.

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
fn ineg<T>(a: T) -> T       where …
```

Add, subtract, multiply and negate are sign-blind on two's-complement words, so
one leaf serves both families.

### Divide and remainder — the signedness split

```ck
fn sdiv<T>(a: T, b: T) -> T where T is i8 or i16 or i32 or i64
fn udiv<T>(a: T, b: T) -> T where T is u8 or byte or u16 or u32 or u64
fn srem<T>(a: T, b: T) -> T where T is i8 or i16 or i32 or i64
fn urem<T>(a: T, b: T) -> T where T is u8 or byte or u16 or u32 or u64
```

This is where signed and unsigned genuinely differ, so this is where two leaves
exist. The split is visible in the `where` clauses rather than hidden in a tag
the backend reads.

### Comparison

`ieq` / `ine` are sign-blind. Ordering splits: `slt sle sgt sge` for the signed
family, `ult ule ugt uge` for the unsigned. The unsigned family also accepts
`Bool` and `bit` — `false < true`, `0 < 1` as unsigned words — a type-acceptance
widening of the same leaf, never a new opcode.

### Bitwise and shifts

`band bor bxor bnot ishl` are sign-blind and include `bit`. Right shift is the
split: `sshr` for signed, `ushr` for unsigned.

### Width coercion — three leaves, and the names say why

```ck
fn ireduce<From, To>(x: From) -> To    // narrowing
fn sextend<From, To>(x: From) -> To    // sign-extending widening
fn uextend<From, To>(x: From) -> To    // zero-extending widening
```

Widening a signed value and widening an unsigned value are different
instructions and different meanings, so they are different names. There is no
`convert` that decides which you meant.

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

This repo's oracle standard library (`tests/corpus/stdlib`) holds **38 units**:

```
Actor      Alloc       Arena     Assert    AssertActor  BootEntry  Bootstrap
Bounds     Bytes       Clock     Floor     Grammar      Http       List
LiteralDSL Log         Mailbox   Meta      Net          Operators  Panic
Prelude    Program     Ring      RouteParser  Slots     StdoutLog  Supervisor
Tcp        Tensor      Test      TestBootstrap  Tick    Time       Types
Udp        Verdict     Wayward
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
| `Time`, `Tick`, `Clock` | the wall clock (nanoseconds, one clock) and the recurring tick |
| `Alloc`, `Arena` | the allocation tier — see below |
| `Net`, `Tcp`, `Udp`, `Http`, `RouteParser` | the network stack |
| `Grammar.ckx`, `LiteralDSL` | the grammar and the literal DSL ([chapter 14](14-grammar.md)) |

Three properties hold across the units this book cites, and each is stated in
the module that owns it:

- **Nothing acquires memory at run time.** Where a unit needs scratch — a
  `timespec`, a wire staging buffer — that region is a **parameter**, owned and
  placed by the caller.
- **Nothing holds a runtime cursor.** Walks are `fn rec<N>` with declared depth
  bounds.
- **A module grows by demand, never speculatively.** `Meta` ships the events its
  closure actually emits; the rest enter with the first page that emits one.

---

## Two standard libraries

`Alloc` and `Arena` in that roster should stop you, because Law 1 names
allocation among the things that do not exist. Both facts are true, and the
reason is the one thing about this repo you have to hold in your head:

**There are two standard libraries, and they are not versions of each other.**

| | `tests/corpus/stdlib` (here) | `CkLang:src/cklang/stdlib` (sibling) |
|---|---|---|
| units | 38 | 20 |
| whose oracle | **this repo's** — what `ckc` is proven against | the self-hosted compiler's |
| `Alloc` / `Arena` | present | **excised** |
| `Http` / `Net` / `Tcp` / `Udp` / `Tensor` | present | absent |
| `Collection` impls (`len`) | present | not yet ported |
| `Types.ck` | 618 lines | 158 lines |
| `Prelude.ck` | 769 lines | 488 lines |

`Floor.ckh` is **byte-identical** between them — verified, and it is the reason
this chapter can be read against either. The floor is the contract; everything
above it is a tree under construction.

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

**Next:** [Grammar](14-grammar.md)
