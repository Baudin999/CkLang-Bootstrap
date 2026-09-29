# 11. Memory

This is the chapter the language exists for.

**There is no allocator.** No `malloc`, no `new`, no arena you grow, no free
list, no garbage collector, no reference counting. There is no runtime that
could contain one.

Every byte a program uses is a number the compiler computed from the source, and
`ckc sizes` is the front end showing you those numbers before anything runs.

---

## Reading `ckc sizes`

```
$ src/rust/target/bootstrap/ckc sizes app --stdlib tests/corpus/stdlib
app/Main.ck
  type Small                    1 B
  newtype Meters                8 B
    = i64                       8 B
  record Boxed                  9 B
    at: i64                     8 B
    tag: u8                     1 B
  data Tree                     16 B
    the cases share one region: max(cases) + tag
    Leaf: Tree::Leaf            8 B
    Node: Tree::Node            16 B
  fn widen                      1 B (frame slots + body allocations)
    frame (this activation)     1 B (frame slots + body allocations)
    stack (deepest call chain)  1 B (frame slots + body allocations)
  fn main                       19 B (frame slots + body allocations)
    frame (this activation)     18 B (frame slots + body allocations)
    stack (deepest call chain)  19 B (frame slots + body allocations)
```

Three things to notice.

**`record Boxed` is 9 bytes.** Eight plus one. It is not rounded to 16 for your
convenience, because rounding up is over-cover and Law 4 says over-cover is as
wrong as under-cover.

**Every `fn` reports two numbers.** `frame` is this activation alone. `stack` is
the deepest call chain reachable from it — the Σ over the bounded call tree. The
second is the one that matters for a stack reservation, and the compiler has it
because the call tree is bounded by construction.

**A type with no static bound is reported *as* unbounded**, never given a number.

---

## Frames, and the number `rec<N>` buys

```ck
fn rec<8> down(n: Int) -> Int = if n == 0 { 0 } else { down(n - 1) }
```

```
fn down                       81 B
  frame (this activation)     9 B
  stack (deepest call chain)  81 B
  rec<8>: a bounded cycle reserves frame x (N+1)
```

9 × (8 + 1) = 81. That is the whole mechanism. A recursive function names the
depth it reserves, and the compiler multiplies.

There is no stack that "might" overflow. There is a reservation with a number on
it, and a program that exceeds its declared depth raises `StackOverflow` through
the ordinary machinery — a lawful, trappable outcome rather than a fault.

---

## What "unbounded" looks like

When the compiler cannot price something, it says so, names the component, and
refuses:

```
fn total                      72 B + unbounded (frame slots + body allocations)
  frame (this activation)     72 B + unbounded
  stack (deepest call chain)  72 B + unbounded
  call.0.<body>: ForIterable — the body did not lower, so its allocations are unknown
fn main                       168 B + unbounded
  call.0.<body>: ForIterable — the body did not lower, so its allocations are unknown
```

and `ckc check` on the same tree gives you the entry point:

```
error[E0760]: `fn main` has no provable memory footprint, so the program's
memory use is not bounded before it runs — the body did not lower, so its
allocations are unknown; run `ckc sizes` to see the composed chain and which
component has no bound
```

The diagnostic carries one fact — *this is unpriced* — plus the verb that finds
the component. Not two facts, per Law 2.

---

## An actor's region

An actor is **one region**, and its composition is stated:

```
actor Counter                                    304 B
  state                                          32 B
    id: u64                                      8 B
    sup: u64                                     8 B
    tick: TickHandle                             8 B
    hits: i64                                    8 B
  call stack                                     NOT COMPOSED (→ plan_call_stack)
  mailbox                                        272 B
    receive<Ping> x 16 slots of 16 B · mutating  272 B
```

`actor_size = header + sizeof(state) + mailboxes`. Every mailbox for every
`receive` lives **inside that one region**, behind the state record, which is
why an actor with five handlers is still one `mmap` and one `munmap`.

The mailbox arithmetic: `16 + capacity × slot_size`, where `slot_size` is one
stamp word plus the message's ABI width. Sixteen slots of sixteen bytes is 256,
plus the 16-byte header, is 272.

> The `call stack` line reads `NOT COMPOSED` today. An actor's region does not
> yet include a reservation for its handlers' deepest call chain. That is a
> known, named hole, and it is stated in the report rather than papered over
> with a plausible number.

---

## Where memory comes from at all

At the very bottom there are two floor operations:

```ck
fn mmap(bytes: usize) -> usize
fn munmap(base: usize, bytes: usize) -> Unit
```

They are the syscall pair, nothing more. `bytes` is a computed number. There is
no growth path, no realloc, and no cursor:

```ck
const K: Int = 4;

fn main() -> Int {
   let base = Floor::mmap((K)::usize);
   let buf  = Region { offset: base, size: (K)::usize };
   let n    = Floor::read_bytes(0, buf, K);
   let b    = (Bytes::at(buf, 0))::Int;
   Floor::munmap(base, (K)::usize);
   b
}
```

`Region` is a `(offset, size)` pair. It is not a smart pointer; it is two words
and the compiler knows both.

An actor's region is acquired by its generated `start` and released by `stop`.
That is the entire lifetime story.

---

## Gating at run time — `--mem`

```sh
ckc run app --mem
ckc test app --mem
```

`--mem` prints **and gates**: the entry actor's calculated arena size beside the
measured high-water mark. If the calculation and the measurement disagree, that
is a failure, not a note.

This is the only place a measurement appears anywhere in the toolchain, and its
job is to check the compiler's arithmetic — never to *provide* a number the
compiler lacked.

---

## Where good bounds come from

Not from a literal you picked. Three sources, in order of preference:

**1. The data's own type.**

```ck
fn lex(src: List<byte>, live: Int, into: List<Token>) -> Int {
   while<src.size> at < live { … }
}
```

`src.size` is the source plex's capacity. A token needs at least one byte, so
the source holds at most `src.size` of them. That is exact in both directions,
and the caller's argument supplies the number: the same `lex` is unbounded in a
build that cannot see the source and bounded at 111 in one that can.

*(**DESIGNED.** This loop does not compile today. [Chapter 5](05-control.md)
carries the three rulings. Two are delivered: `lex` accepts a `List<byte, 111>`
and `src.size` reads 111 in its stamp. The third, `while<src.size>`, is still
`E0125`, so write the loop bound as a literal and know that you are then
holding one fact in two places. That is what the gap costs.)*

**2. A shape that removes the need for a bound.** In the calculator, the parser
emits a node only after both its children, so every child's index is smaller
than its parent's. Walking the pool forward from 0 therefore always finds
operands already computed:

> No stack, no `rec<N>`, no depth to bound — the shape of the data pays for the
> shape of the walk.

And it pays twice: the same ordering makes lexical scope a *cursor* over an
array rather than a stack.

**3. A measurement, fenced.** When a bound genuinely depends on input a build can
see but a program cannot, it is measured at build time by an `init` root, written
into the manifest, and **re-checked in full** by the bounded phase — which
believes nothing. That is [chapter 17](17-calculator.md).

---

## Shunting-yard beats recursive descent, for a reason

A recursive-descent parser puts nesting depth in the **frame chain**, so its
bound is a `rec<N>` written beside a function and its cost is frames.

A shunting-yard parser puts nesting depth in a **plex**, so its bound is a field
in a manifest.

```
((1 + 2) * (3 + 4)) - 5     stands four deep
```

Four is then a number in a file people read, rather than a frame nobody priced.
This is a real architectural consequence of Law 1, and it is the kind of choice
the language pushes you toward without ever mentioning parsers.

---

## The whole point, in one program

Here is a compiler whose memory is not a function of its input:

```ck
fn answer(path: String<64>) -> Int {
  let source: List<byte,    Project::measured.source> = zeroed;
  let tokens: List<Token,   Project::measured.tokens> = zeroed;
  let nodes:  List<Node,    Project::measured.nodes>  = zeroed;
  let env:    List<Binding, Project::measured.binds>  = zeroed;
  let ops:    List<Kind,    Project::measured.ops>    = zeroed;
  let args:   List<Int,     Project::measured.args>   = zeroed;
  let values: List<Int,     Project::measured.nodes>  = zeroed;

  let live = read_exactly(path, source, probe);
  Lex::lex(source, live, tokens);
  let tree = Parse::parse(tokens, nodes, ops, args, env);
  Fold::fold(nodes, tree.nodes, env, binds, values, tree.answer)
}
```

Every plex is a local in **one frame**, so `ckc sizes` prices the entire compiler
by pricing one function. No ring, no window, no carry, no lookahead, no seat, no
mailbox, no actor.

That version is DESIGNED — it needs constant expressions in size positions, which
is the one open defect with six faces ([chapter 16](16-gaps.md)). But it is what
the Laws are for, and it is why they are worth the friction.

---

**Next:** [`init`](12-init.md)
