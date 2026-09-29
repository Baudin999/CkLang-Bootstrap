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
  let source: List<byte,    Project::measured.source> = [];
  let tokens: List<Token,   Project::measured.tokens> = [];
  let nodes:  List<Node,    Project::measured.nodes>  = [];
  let env:    List<Binding, Project::measured.binds>  = [];
  let ops:    List<Kind,    Project::measured.ops>    = [];
  let args:   List<Int,     Project::measured.args>   = [];
  let values: List<Int,     Project::measured.nodes>  = [];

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

## `heap<N>`: a budget for what nothing can bound

> **Status: DESIGNED. NOT IMPLEMENTED.** None of this section compiles. The
> bootstrap refuses the actor header with `E0103` and the `?` bound with
> `E0001` (fixture `docs/examples/heap_actor_does_not_parse`, which fails the
> day either one parses). No cell runs any of it. The one delivered piece is
> the literal the budget is written in: `DataSize`, `100MiB`
> *(DELIVERED — cells `datasize_literal_folds_each_binary_prefix`,
> `datasize_decimal_suffix_does_not_lex`)*.

Everything above this section is the rule. This section is the one exception,
and the design treats every use of it as a defect the compiler must try to
remove.

### The design

```ck
mod Compiler

actor heap<100MiB> Compiler "the number of files and of AST nodes is decided by the input" {
   let mut nodes:   List<Node, ?>   = [];
   let mut symbols: List<Symbol, ?> = [];

   fn spawn() -> Unit {}

   fn receive<Source>(m: Source) -> Unit effect Heap {
      Parse::parse(m, nodes, symbols);
   }
}
```

```ck
mod Parse

fn parse(src: Source, nodes: List<Node, ?>, symbols: List<Symbol, ?>) -> Unit effect Heap {
   …
}
```

Five parts, each one fixed:

1. **`heap<N>` sits on the actor where `rec<N>` sits on a `fn`**: after the
   keyword, before the name. `N` is a `DataSize`, so `heap<100MiB>` is
   104,857,600 bytes and `heap<100>` or `heap<30s>` is a type error.
2. **The reason string is mandatory and non-empty**, like a `Panic::raise`
   hint. It says why nothing could bound this state, for whoever reads the
   budget next.
3. **`List<T, ?>` lives only in the state of a `heap<N>` actor.** Not in a
   record field, a `fn` local, a `const`, or the state of an actor without a
   budget. `?` is the existing spelling for a plex with no compile-time bound
   ([chapter 12](12-init.md)); no new keyword is added for it.
4. **`effect Heap` marks every function that grows a `?` plex.** The growth
   lands in the heap of the actor running the call, so a function carrying
   `effect Heap` is callable only from a `heap<N>` actor's handlers.
5. **Growth past `N` raises `OutOfMemory`**, which traps like any other raise
   ([chapter 8](08-errors.md)). There is no `free` and no collector. The heap
   is the actor's arena, released whole by `stop`, the same lifetime as its
   region.

What `ckc sizes` would print for it (designed output, not a run):

```
actor Compiler                   304 B + heap<104857600>
  state                          …
  heap<104857600>                the number of files and of AST nodes is decided by the input
```

### Why: what it solves

Some programs have state that neither the source nor the build can bound.

- **A compiler.** `init` can measure the byte count of every file. It cannot
  measure how many AST nodes those bytes produce without parsing them, which
  means running the compiler at build time and adding a manifest field for
  every plex it holds: tokens, nodes, symbols, scopes, types, IR. The
  calculator does this for six plexes ([chapter 17](17-calculator.md)). A real
  compiler has dozens, and the work grows with each one.
- **A saturation theorem prover.** Its clause database grows with the search,
  and its completeness depends on keeping every derived clause.

Both are bounded anyway, because the machine is. A C program has the same
limit and finds it at run time, through the OOM killer. `heap<N>` makes the
program write that limit down.

So **Law 1 still holds**: `N` is a number in the source, and `ckc sizes`
prints a total for the whole program, fixed regions plus budgets. What gives
way is exactness. `N` is chosen, not computed, and every run that stays under
it over-covers. That is a Law 4 question, and it is open (below).

It also draws the line between two kinds of program:

| | pure | impure |
|---|---|---|
| `effect Heap` reachable from `main` | no | yes |
| every bound is | computed or measured | at least one is chosen |
| `ckc sizes` reports | a number | a number, with each budget and its reason |

`init` keeps its own rule ([chapter 12](12-init.md)): it may hold `List<T, ?>`
with no budget at all, because it is never shipped. In the program, `?` needs a
`heap<N>` actor to live in. The spelling means one thing in both places, a plex
with no compile-time bound. What differs is who pays for it: the build, or a
written budget.

### Compiler rigor: finding what must not be on the heap

There are no warnings in this language, so "the heap is a bad idea" cannot be
a nag. Each rule below is a refusal, and together they leave `?` only where
nothing could bound the state.

**Rule 1. A `?` plex whose growth the compiler can count is refused.** A plex
grows at its append sites. When every append site runs a bounded number of
times in the actor's life (reached only from `spawn`, and only inside loops
with known bounds), the compiler adds the counts and has a bound. Declaring
that plex `?` claims no bound exists, which is false, and Law 4 refuses a
false claim in either direction. The diagnostic names the bound it found.

What survives Rule 1 is growth driven by a `receive` or a tick. How many
messages arrive is decided outside the program, so no count exists. That is
the compiler above: one `Source` message per file.

**Rule 2. `?` outside a `heap<N>` actor's state is refused.** A `fn` local, a
record field, a `const` and a budget-free actor are each a position with no
budget behind them. The diagnostic names the actor the plex should move into,
or says that none exists.

**Rule 3. `effect Heap` is exact.** Effect rows already refuse over-cover
([chapter 10](10-effects.md#effect-rows)): a function naming `Heap` whose body
grows no `?` plex is refused, and one that grows a plex without naming it is
refused. So `effect Heap` marks exactly the functions that grow memory, and
one search finds all of them.

**Rule 4. A budget with nothing to spend it on is refused.** `heap<N>` on an
actor with no `?` plex in its state is refused, and so is an empty reason
string.

**Rule 5. `ckc sizes` reports the reach.** It lists every `heap<N>` actor with
its budget and reason, and every function reachable from `main` that carries
`effect Heap`. Everything absent from that list is pure and carries a computed
number.

### Examples

**Refused by Rule 1: a lexer that thinks it needs a heap.**

```ck
actor heap<1MiB> Lexer "a token list" {
   let mut tokens: List<Token, ?> = [];

   fn spawn() -> Unit effect File, Heap {
      let src = File::read(path, Project::measured.source);
      Lex::lex(src, tokens);   // one append per iteration of while<src.size>
   }
}
```

The only append runs inside `while<src.size>`, and the loop is reached only
from `spawn`. So the list holds at most `Project::measured.source` tokens.
The fix the diagnostic names is `List<Token, Project::measured.source>` in a
plain actor, with `heap` and `effect Heap` both removed.

**Refused by Rule 2: a heap plex in a function local.**

```ck
fn collect(src: Source) -> Int effect Heap {
   let seen: List<Symbol, ?> = [];   // no budget behind this position
   …
}
```

**Accepted: the compiler.** The actor under "The design" above survives every
rule. Its `?` plexes grow in `receive<Source>`, so the message count drives
them (Rule 1). They live in a `heap<N>` actor's state (Rule 2).
`receive<Source>` and `Parse::parse` both grow a `?` plex and both name
`effect Heap` (Rule 3), and the budget has a reason and state to spend it on
(Rule 4).

**Accepted: the saturation prover, with the budget as an answer.**

```ck
data Verdict { Proved, Refuted, Exhausted }

actor heap<8GiB> Prover "saturation keeps every derived clause; completeness needs all of them" {
   let mut clauses: List<Clause, ?> = [];

   fn spawn() -> Unit {}

   fn receive<Step>(m: Step) -> Unit effect Heap {
      trap (e: OutOfMemory) {
         Report::verdict(Verdict::Exhausted);
         stop();
      }
      Saturate::step(clauses);   // one bounded step per message
   }
}
```

Each message is one bounded step, so indefinite search is an actor and never
an unbounded loop ([chapter 5](05-control.md)). Reaching the budget is not a
crash. It is the third answer a prover with a stated limit gives, `Exhausted`,
beside `Proved` and `Refuted`.

### What stays open

1. **Law 4's scope.** A chosen `N` over-covers on every run below it, and Law 4
   as written refuses over-cover. The design needs an owner ruling that
   separates a chosen bound from a computed one. The ruling would mark it in
   the source, as `heap<N>` and `const MAX_SOURCES` already do, and `ckc sizes`
   would report it as a budget, never as a proof.
2. **`--mem`.** The gate requires calculated equals measured. That cannot hold
   for a budget. For a `heap<N>` actor it would check the fixed part for
   equality and the heap's high-water mark against `N`.
3. **Reservation.** Either the actor maps all of `N` when it starts, relying
   on the kernel to commit pages lazily, or the heap grows in chunks, which
   brings back a run-time allocation path. Not decided.
4. **Rule 1 needs derived bounds.** The diagnostic names
   `List<Token, Project::measured.source>`, a bound that is itself DELIVERED:
   a const record's field is a number the compiler has in a size position
   (cell `project_const_field_bounds_a_list`). The diagnostic is DESIGNED.

---

**Next:** [`init`](12-init.md)
