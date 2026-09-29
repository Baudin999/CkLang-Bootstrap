# 17. Worked example: the calculator

> **Status: DESIGNED.** This project does not compile against the pinned
> bootstrap — `ckc check` reports 87 errors today, and the breakdown is at the
> end of this chapter. It is included because it is the clearest statement of
> what the Laws are *for*, and because every one of those 87 errors traces to a
> named row in [chapter 16](16-gaps.md).

The calculator is the excuse. The experiment is the split.

**The claim being tested:** a compiler's memory does not have to be a function of
its input, and the machinery a compiler normally spends proving that — rings,
windows, carries, seats, mailboxes — exists only because the compiler refuses to
be told its input's size.

Tell it, and **2,417 of the CkLang compiler's 15,121 lines have nothing left to
do.**

The example lives at `CkLang:tests/examples/calculator2/`.

---

## The experiment, stated once

`init` is constant folding that reaches effects ([chapter 12](12-init.md)).
Here it folds *the widest file in this directory* to `111`, once the evaluator
may call `getdents64`, and `main` is compiled against `111` exactly as against
a literal:

```
nondeterministic  ──▶   init   ──▶  six numbers  ──▶   main   ──▶  deterministic
  a directory,                       the fence                      the artifact
  an arena, unbounded loops
```

Everything else in this chapter is a consequence of that line. The six
`at >= n` checks are what make it safe to fold with an evaluator nobody
proved. The manifest is the fold's result, checked in and diffed like any other
source.

---

## The language being compiled

```
program := binding* answer          expr := term (('+'|'-') term)*   left-assoc
binding := 'let' name '=' expr      term := atom (('*'|'/') atom)*   binds tighter
answer  := expr                     atom := number | name | '(' expr ')'
```

`//` runs to end of line. Names are lowercase words, numbers are whole. That is
all of it.

```
12 + 23                    →  35        sum.calc
let x = 23
let y = 12 / 6 + 2
x + y                      →  27        bindings.calc
2 + 3 * 4                  →  14        precedence.calc
((1 + 2) * (3 + 4)) - 5    →  16        nesting.calc
6 - 2 - 1                  →   3        assoc.calc
6 / 12                     →  REFUSED   inexact.calc
```

That last line is the only interesting thing about the language, and it was not
a choice — [chapter 1](01-laws.md) shows the two Laws that pick it. It is refused
at **compile** time, because the calculator has no inputs, so every program is
constant-foldable.

---

## The split

| | **`init` — prep** | **`main` — the program** |
|---|---|---|
| memory | arena, grown | plexes, exact, from the manifest |
| loops | unbounded | bounded by a plex's capacity |
| effects | `Dir`, `Arena`, `File` — all `unspecified` | none unspecified |
| may | walk a directory, hold a whole corpus | neither |
| output | **one record**, which the build fences | an answer |
| runs | at build time, never shipped | this is the artifact |
| determinism | none, and none is claimed | total, and it is the whole purchase |
| trusted | **no** | it is the proof |

`project.ck` declares both roots in its `config` block
([chapter 2](02-programs.md#the-two-roots)):

```ck
config {
  init: Prep::measure,
  main: Main::answer_the_corpus,
}
```

The compiler checks both names against the stdlib's `record Config`
(DELIVERED) and enters at `main` (DELIVERED, cell
`config_main_enters_at_the_named_fn`). The build runs `init` and writes the
record it returns below the fence (DELIVERED,
[chapter 12](12-init.md#what-the-build-does)), and `Extent` is a record it can
write: six `Int` fields, each a scalar the bootstrap carries. What does not run
is prep itself, which walks a directory into an arena and holds a
`List<T, ?>`, and both are DESIGNED.

[Chapter 12](12-init.md) defines `init` on one file. This chapter scales it:
prep walks a directory and answers six numbers instead of one, and each is
re-checked by the station that would overrun it ("Nothing prep says is
believed", below).

---

## What is folded, and what is not

[Chapter 12](12-init.md#what-is-folded-and-what-is-not) states the general
case and the three conditions on the fold. Here the admissible world is the one
number above the fence that is a choice rather than a measurement:

```ck
const MAX_SOURCES: Int = 8;
```

Prep refuses a corpus wider than that. `Lex::keep` and `Parse::place` refuse a
source wider than the fence. The second condition, one operator per plex, is
the calculator's live risk: `Extent` is six `Int`s under `max`, and it escapes
only because `main` folds one source.

---

## What makes the split cheap: one law, two storages

The obvious failure mode is that prep needs its own lexer — two spellings of one
law, and Law 2 forbids it. It does not, because the stations are
size-polymorphic:

```ck
fn lex(src: List<byte>, live: Int, into: List<Token>) -> Int
```

```
prep:      Lex::lex(scratch, live, tokens)     //  src.size = ?,   into.size = ?
compiled:  Lex::lex(source,  live, tokens)     //  src.size = 111, into.size = 16
```

And because a station's loop bound is its plex's own capacity — `while<src.size>`
read off the parameter ([chapter 5](05-control.md)), never a literal written
beside it — **the same source is unbounded in prep and bounded in the compiler.** The obligation comes from the
instantiation, not from the code.

This is the result worth keeping even if nothing else here survives.

---

## The manifest is the delivery mechanism

`init` **returns** its measurement; the build writes it down. The manifest
declares the shape above the fence and holds one value of it below:

```ck
record Extent {              const measured: Extent = Extent {
  source: Int,                 source: 111,
  tokens: Int,                 tokens: 16,
  nodes:  Int,                 nodes:  9,
  binds:  Int,                 binds:  2,
  ops:    Int,                 ops:    4,
  args:   Int,                 args:   3,
}                            };
```

The record's name, the fence, and the rule that the build writes what `init`
returns without comparing it are [chapter 12](12-init.md#the-fence)'s; nothing
about them is particular to the calculator.

### One field per plex

`ops` and `args` were one field once, on the reasoning that an operator stack and
its operand stack "rise together." They do not: a binary operator holds one fewer
than the operands it feeds, and `(` sits on `ops` alone.

The alias did not read as a mistake — it read as economy — and it sized `args`
one slot short, so `precedence.calc` refused **itself** with `Overran`.

A shared bound is legitimate only where the identity is definitional. `values`
and `binds` are one slot per node and always will be, which the type says by
sharing the pool's `n`. Anywhere else it is a bound that is correct by luck.

### Maxima, and exact

These are maxima over the corpus, so one binary compiles any source in it, and
they are **exact** — prep walked every file, so it has no reason to round up, and
over-cover is as wrong as under-cover. There is no `MAX_` here and no envelope.
The bound *is* the corpus.

---

## Nothing prep says is believed

Every bound is checked, by the station that would overrun it, at the moment it
would:

| bound | checked by | refusal |
|---|---|---|
| `.source` | `read_exactly` fills it; a one-byte `probe` must not arrive | `Stale` |
| `.tokens` | `Lex::keep` refuses the write past capacity | `Overran` |
| `.nodes` | `Parse::place` | `Overran` |
| `.binds` | `Parse::place` over `env` | `Overran` |
| `.ops` | `Parse::place` over `ops` | `Overran` |
| `.args` | `Parse::place` over `args` | `Overran` |

So the trusted base does not include prep. It includes **six `at >= n`
comparisons**, where `n` is a number the type carries.

The probe byte is not decoration. A second read into the *tail* of a full plex is
a read of zero bytes, and a read of zero bytes answers 0 whatever the file still
holds — so the check would have been vacuous for exactly the widest source in the
corpus, the one that set the bound. The whole weight of "believe nothing" rests
on that line, and the version that read the tail was checking nothing where it
mattered most.

---

## What the split deleted

The whole bounded compiler, after prep has run:

```ck
fn answer(path: String<64>) -> Int {
  let source: List<byte,    Project::measured.source> = [];
  let probe:  List<byte,    1>                        = [];
  let tokens: List<Token,   Project::measured.tokens> = [];
  let nodes:  List<Node,    Project::measured.nodes>  = [];
  let env:    List<Binding, Project::measured.binds>  = [];
  let ops:    List<Kind,    Project::measured.ops>    = [];
  let args:   List<Int,     Project::measured.args>   = [];
  let binds:  List<Int,     Project::measured.nodes>  = [];
  let values: List<Int,     Project::measured.nodes>  = [];

  let live = read_exactly(path, source, probe);
  Lex::lex(source, live, tokens);
  let tree = Parse::parse(tokens, nodes, ops, args, env);
  Resolve::resolve(source, tokens, nodes, tree.nodes, env, tree.bindings, binds);
  Fold::fold(nodes, tree.nodes, env, binds, values, tree.answer)
}
```

No ring, no window, no carry, no lookahead, no seat, no mailbox, no actor, no
instance roster. Every plex is a local in one frame, so `ckc sizes` prices the
compiler by pricing **one function**.

There is exactly **one `trap`** in the program: every station raises and none of
them catches, so the five lines above are written as if nothing can go wrong —
because from their point of view, nothing can.

Three smaller things fell out on the way:

- **Shunting-yard instead of recursive descent** puts nesting depth in a *plex*
  rather than the frame chain, so its bound is `ops` in the manifest instead of a
  `rec<N>` written beside a function. `((1 + 2) * (3 + 4)) - 5` stands four deep,
  and four is a number in a file rather than a frame nobody priced.
- Because that emits children before parents, **`Resolve` and `Fold` each walk
  the pool forward once** and neither recurses. The shape of the data pays for
  the shape of the walk — twice, since the same ordering makes scope a *cursor*
  over `env` rather than a stack.
- **Resolution is a station, not a call inside the parser.** `Parse` sees tokens,
  never bytes; the only comparison it could write was `len == len`, and under
  that test every one-byte name is every other one-byte name. The fix was not a
  better line — it was giving the question to the station that can see the
  source.

---

## Status — measured, not remembered

`Syntax.ck` checks clean on its own. The project as a whole reports **87 errors**
today:

```
$ cd ~/Projects/CkLang    # this example lives in the sibling repo
$ bin/ckc-bootstrap-v2/ckc check tests/examples/calculator2 \
    --stdlib src/cklang/stdlib | grep -c '^error\['
87
```

By code:

| count | code | what it is |
|---:|---|---|
| 34 | `E0301` | unresolved name — mostly `Project::…`, which needs the manifest in scope |
| 14 | `E0125` | |
| 14 | `E0124` | `while<n>` over a const-generic |
| 6 | `E0048` | expected expression |
| 4 | `E0001` | |
| 3 | `E0088` | |
| 3 | `E0013` | unexpected token at top level |
| 2 | `E0146` | same-precedence chain without parentheses |

Every one traces to a row in [chapter 16](16-gaps.md).

> The previous version of this paragraph claimed **49** errors and had drifted. A
> number in prose is a claim with no machine behind it — which is the failure
> mode this whole project is about. The command above is printed so the number
> can be re-derived rather than believed.

The proposals it is waiting on:

| proposal | what it is |
|---|---|
| a **constant expression** is first-class wherever a literal is | `List<T, Project::measured.nodes>`, `while<n>` over a const-generic, `if at >= m` |
| `Project::…` resolves at all | the manifest is a module the program can name; DELIVERED in this repo's `ckc` (cell `project_manifest_is_the_module_project`), not in the pin the count above was measured with |
| `Floor::read(fd, plex)` | the leaf takes a plex, not a `Region` plus a length beside it |
| `xs[a..b]` | a range as an **index**, answering a plex |
| `effect X unspecified` / `List<T, ?>` | prep's two operations, and the enforcement point |

Nothing here has run, so the six cells in `Main.ck` — 35, 27, 14, 16, 3, and the
refusal — are **claims rather than results**. They are written as cells so that
when the first row lands they become results without an edit.

That gap has already cost something: `bindings.calc → 27` was written in four
places while the code answered 8, and no reader caught it, **because reading is
not running.**

---

## Six things still open

1. **The fold must be a function of content, not enumeration order.** Condition 1
   above, and nothing checks it: directory order varies by filesystem, and a
   manifest that depends on it is not reproducible. Three cells would settle it —
   prep over a shuffled corpus, prep twice over the same corpus, prep over the
   corpus minus one file.
2. **`init` may not read below the fence**, or the measurement depends on the
   last measurement and you have a fixpoint instead of a build.
3. **Dependency composition.** If a project depends on `L`, prep must walk `L`'s
   closure and the manifest records the *closure's* numbers — so a version bump
   can move your memory contract. That makes bounds a **versioned API surface**,
   and it should be decided before `deps` is ever non-empty.
4. **`init` carries no STEP claim**, so a build can hang where a program cannot.
   That is the one place the Laws deliberately do not reach, and it is better
   said out loud than discovered.
5. **Neither does `main`, and that one is not deliberate.** See
   [chapter 16](16-gaps.md) — the manifest is exactly what would make STEP counts
   computable, and what blocks it is `while<N>`'s per-loop bound.
6. **`sources` is measured but `init` does not return it.** The build writes
   `init`'s returned `Extent` below the fence; the corpus list is a `const`
   beside it that `init` never writes, so it can drift from the directory prep
   actually walked. The v1 design had no such hole — prep
   emitted `.ck` text and wrote the list itself — so this arrived with the change
   that made prep unable to write at all. The stated reason for keeping it out
   does not force it out, either: a record's field may not take its capacity from
   a *sibling field*, and `List<String<64>, MAX_SOURCES>` takes its capacity from
   a project const, so it can be a field of `Extent` with a `count: Int` beside
   it.

---

## The files

```
project.ck        the manifest: two roots, and the measured fence
Prep.ck           the unsafe phase — the only unbounded code here
Syntax.ck         Kind, Token, Shape, Node, Binding, Refusal. Types only
Lex.ck            bytes → tokens          size-polymorphic
Parse.ck          tokens → tree           shunting-yard, flat pool, no bytes
Resolve.ck        tree → binds            one cursor; the only byte comparison
Fold.ck           tree → answer           one forward pass; exact division
Main.ck           read_exactly, the conveyor, the trap, six cells
Calculator.ckh    the design argument in full
*.calc            six fixtures, five answers and one refusal
```

---

**Back to:** [the index](README.md)
