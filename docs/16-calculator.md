# 16. Worked example: the calculator

> **Status: DESIGNED.** This project does not compile against the pinned
> bootstrap — `ckc check` reports 87 errors today, and the breakdown is at the
> end of this chapter. It is included because it is the clearest statement of
> what the Laws are *for*, and because every one of those 87 errors traces to a
> named row in [chapter 15](15-gaps.md).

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

`init` is not a phase, and it is not a configuration step. It is **constant
folding, extended to reach effects** — and the direction it runs in is the whole
of the idea.

`2 + 3` folds to `5` because the compiler can evaluate it before anything runs.
*The widest file in this directory* folds to `111` for exactly the same reason,
once the evaluator is allowed to call `getdents64`. The fence in `project.ck` is
where that fold's result is written down, and `main` is then compiled against
`111` precisely as it is compiled against `5`. Neither literal knows where it
came from, and neither has to.

So the split is one arrow, and it runs one way:

```
nondeterministic  ──▶   init   ──▶  six numbers  ──▶   main   ──▶  deterministic
  a directory,                       the fence                      the artifact
  an arena, unbounded loops                                         that flies
```

Everything else in this chapter is a consequence of that line. The four rules of
a prep program are what keep the fold honest. The six `at >= n` checks are what
make it safe to fold with an evaluator nobody proved. The manifest is the fold's
result, checked in and diffed like any other source.

It is also why the split needs **no new law.** A fold answers a constant, and a
constant in a size position is Law 1 in its ordinary form — the compiler does not
learn a new kind of number here, it learns one more way to compute one. The same
is true of the fence: `init`'s return type is an ordinary record, so the build's
check is ordinary type equality plus one comparison by value.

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

`project.ck` declares both roots, which is what gives `unspecified` a
*definition* rather than a convention:

```ck
init Prep::measure
main Main::answer_the_corpus
```

```
reachable from `init`  ──  may name unspecified effects
reachable from `main`  ──  may not
reachable from both    ──  may not, and therefore serves both
```

A prep program is not "the one you remember to run first." It is **everything
reachable from `init`**, which makes the rule a check.

### The four rules of a prep program

1. **It may name unspecified effects.** `effect Dir unspecified` and
   `effect Arena unspecified` — two operations between them, and they are the
   only unbounded things in the tree. A bounded program that names one, or holds
   a `?`-bounded plex, is a compile error. That is the whole enforcement.
2. **It emits a measurement, never behavior.** `init` *answers* an `Extent` and
   the build writes it down; prep has no way to write a file at all.
3. **Nothing it says is believed.** The bounded phase re-checks every number it
   was handed, exactly, both directions. Prep is a hint generator and the bounded
   phase is the proof, which is what makes rule 1 safe.
4. **It carries no claim.** No STEP count and no size claim — Laws 1 and 5 do not
   reach prep, because prep is not the thing that flies. **In exchange it may
   never state a behavioral result, only a measurement**, which rule 3 then
   checks.

Rule 4 is a trade and both halves are load-bearing. The exemption is paid for by
the restriction: an `init` that could state a *result* would be an unproved phase
making claims, and rule 3 would have nothing left to check it against.

---

## What is folded, and what is not

The sentence to be careful with is "prep folds an unknown world into numbers."
It does not, and the difference decides what the artifact is.

There are two unknowns here and only one of them folds:

- **Unknown to the author, known to the build.** The corpus is on disk when prep
  runs. The fold is total, its answer is a constant, and everything above holds.
  This is calculator2.
- **Unknown to the build.** A source someone writes next year. There is no value
  to fold, so nothing folds. A number measured on the corpus you had and imposed
  on a world you never saw is a bet, not a fold.

The honest statement is therefore not that the unknown world is folded away. It
is that **the project declares an admissible world and refuses everything outside
it.** `project.ck` already says so, above the fence, in the one place a number
there is a choice rather than a measurement:

```ck
const MAX_SOURCES: Int = 8
```

Prep refuses a corpus wider than that. `Lex::keep` and `Parse::place` refuse a
source wider than the fence. Refusal is the answer for the world outside the
boundary, and for the domains in [chapter 1](01-laws.md) it is the answer you
want: a program that *usually* fits is a program that failed.

### Three conditions on the fold

Constant folding is sound only when the evaluator is a function of its input.
That does not stop being true because the evaluator reads a directory. Two of
the three conditions are unchecked today.

1. **The fold must be a function.** Same corpus, same numbers — order-
   independent, idempotent, and monotone as the corpus grows. Break this and the
   *build* is nondeterministic: two people compiling identical sources get two
   different memory contracts, and "deterministic artifact" is true one level
   down and false one level up. Maxima are commutative, so this holds today by
   luck rather than by design.
2. **The fold must use the right operator for each plex.** A plex that resets
   between sources folds with `max`. A plex that lives for the whole run — an
   intern pool, a module table, an error list — folds with `+`. `Extent` is six
   `Int`s under a single operator and cannot say which of the two a field is, so
   a fold with the wrong operator answers a well-typed number that is not a
   bound. No type catches it. The calculator escapes it only because `main` folds
   one source.
3. **Refusal must be an acceptable answer.** It already is, by the six checks in
   "Nothing prep says is believed" below. It is worth stating as a commitment
   rather than leaving as a consequence.

### What the fold delivers, and what it does not

**Space, completely.** A fixed layout, no allocation, no growth, priced by
`ckc sizes` before anything runs.

**Time, not yet.** Law 5 wants a STEP count for every fn, receive and program,
and the manifest is exactly what would make one computable — `while<N>`'s
per-loop bound is what blocks it ([chapter 15](15-gaps.md), and open item 5 at
the end of this chapter). Until that closes, "deterministic" in this chapter
means deterministic *in space*. Law 5 is a peer of Law 1, so the claim does not
get to ride on the space half alone.

---

## What makes the split cheap: one law, two storages

The obvious failure mode is that prep needs its own lexer — two spellings of one
law, and Law 2 forbids it. It does not, because the stations are
size-polymorphic:

```ck
fn lex<n, m>(src: List<byte, n>, live: Int, into: List<Token, m>) -> Int
```

```
prep:      Lex::lex(scratch, live, tokens)     //  n = ?,   m = ?
compiled:  Lex::lex(source,  live, tokens)     //  n = 111, m = 16
```

And because a station's loop bound is its plex's own capacity — `while<n>` over a
const-generic, never a literal written beside it — **the same source is
unbounded in prep and bounded in the compiler.** The obligation comes from the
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
}                            }
```

**The language reserves no name for that record.** `Extent` is this project's
word — Law 2, because a reserved identifier is a name with a second meaning. So
the manifest type is not *declared* to be the manifest type; it **is `init`'s
return type**, which is one fact in one place:

```
init X::f    requires   f : () -> T   for a record T declared in the manifest
the fence    holds      one const of that same T
```

That costs the compiler nothing new — ordinary type equality plus one arity
constraint on a root. The build runs `init`, gets a `T`, and compares it with the
fenced `T` **by value**: no serialization schema, no field mapping, and a
disagreement can name the field that moved.

It also deletes prep's text generator, and with it prep's ability to write files
at all. An unsafe phase that cannot write is a much smaller thing to trust.

What may be a field of `T` needs no rule of its own: **a record's field cannot
take its capacity from another field**, so a measured list simply cannot live
inside it. Ordinary record law, not a carve-out for manifests.

### One field per plex

`ops` and `args` were one field once, on the reasoning that an operator stack and
its operand stack "rise together." They do not: a binary operator holds one fewer
than the operands it feeds, and `(` sits on `ops` alone.

The alias did not read as a mistake — it read as economy — and it sized `args`
one slot short, so `precedence.calc` refused **itself** with `Overran`.

A shared bound is legitimate only where the identity is definitional. `values`
and `binds` are one slot per node and always will be, which the type says by
sharing the pool's `n`. Anywhere else it is a bound that is correct by luck.

### Why a manifest and not a generated side-file

- **Hermetic build.** Ship the manifest with the sources and the receiver builds
  the same binary with the same bounds. The numbers are an input the build was
  given, not a report it emitted.
- **The memory contract is a reviewable file.** For the domains CkLang targets,
  that is the certification artifact — a budget someone signs, not a log someone
  greps.
- **The ratchet is a manifest diff.** A change that raises `nodes` from 9 to 11
  says so in one line, in the file people already read.
- **`ckc sizes` and the manifest can be checked against each other.** The
  manifest claims a cost, `sizes` computes it, disagreement fails the build.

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
  let source: List<byte,    Project::measured.source> = zeroed;
  let probe:  List<byte,    1>                        = zeroed;
  let tokens: List<Token,   Project::measured.tokens> = zeroed;
  let nodes:  List<Node,    Project::measured.nodes>  = zeroed;
  let env:    List<Binding, Project::measured.binds>  = zeroed;
  let ops:    List<Kind,    Project::measured.ops>    = zeroed;
  let args:   List<Int,     Project::measured.args>   = zeroed;
  let binds:  List<Int,     Project::measured.nodes>  = zeroed;
  let values: List<Int,     Project::measured.nodes>  = zeroed;

  let live = read_exactly(path, source, probe);
  Lex::lex(source, live, tokens);
  let tree = Parse::parse(tokens, nodes, ops, args, env);
  Resolve::resolve(source, tokens, nodes, tree.nodes, env, tree.bindings, binds);
  Fold::fold(nodes, tree.nodes, env, binds, values, tree.answer)
}
```

No ring, no window, no carry, no lookahead, no seat, no mailbox, no actor, no
instance manifest. Every plex is a local in one frame, so `ckc sizes` prices the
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

Every one traces to a row in [chapter 15](15-gaps.md).

> The previous version of this paragraph claimed **49** errors and had drifted. A
> number in prose is a claim with no machine behind it — which is the failure
> mode this whole project is about. The command above is printed so the number
> can be re-derived rather than believed.

The proposals it is waiting on:

| proposal | what it is |
|---|---|
| a **constant expression** is first-class wherever a literal is | `List<T, Project::measured.nodes>`, `while<n>` over a const-generic, `if at >= m` |
| `Project::…` resolves at all | the manifest is a module the program can name |
| `zeroed` | a plex at rest, as an initializer |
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
   [chapter 15](15-gaps.md) — the manifest is exactly what would make STEP counts
   computable, and what blocks it is `while<N>`'s per-loop bound.
6. **`sources` is measured but sits outside the compared value.** The build
   compares `init`'s returned `Extent` with the fenced one by value; the corpus
   list is a `const` beside it that no comparison covers, so it can drift from
   the directory prep actually walked. The v1 design had no such hole — prep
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
