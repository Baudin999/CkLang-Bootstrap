# Traps — algorithms_BFS_trapped

Declared gap between this app (full intended CkLang) and today's unfinished
compiler. Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`); ratchet down as the compiler grows.

**No front-end traps.** `ckc check --traps` reports the app clean, so this file
carries no `### Main.ck` block. Everything below is typecheck and beyond.

## 1 · Typecheck — `ckc check` (15 errors)

### The shrinking tail (E0702) — 5 errors, and the headline finding

```
error[E0702]: argument has type `List<Edge, 15>`, parameter declared with type `List<Edge, 16>`
  --> Main.ck:130:46
130 |     [e, ..rest] -> offer(discover(w, e.dst), rest)

error[E0702]: argument has type `List<i64, 15>`, parameter declared with type `List<i64, 16>`
  --> Main.ck:138 (drain), 168 (reachable), 177 and 178 (only_new)
138 |     [v, ..rest] -> drain(g, offer(w with { queue: rest }, out_edges(g, v)))
```

**Every fold in every one of these apps is a recursion over a shrinking list,
and today none of them can be written.** `[v, ..rest]` on a `List<T, 16>` binds
`rest : List<T, 15>`, which is correct — docs/types.md · "Collections carry a
maximum size" makes the bound part of the type's identity, and the tail's
maximum genuinely is one smaller. Passing it back to the function's own
`List<T, 16>` parameter is therefore a real type error, not a compiler bug.

The language's answer is to be generic in the bound —

```
fn offer<n: Size>(w: Wave, pending: List<Edge, n>) -> Wave = …
```

— and that fails too. Re-measured here as a standalone probe rather than taken
from `algorithms_DFS_trapped/trap.md` § 1, which reports the same pair:
**E0706 ×2 + E0708 ×2** (`cannot determine type argument n for count`;
`turbofish provides 0 type arguments, count declares 1`): inference is synthesis-only so `n` is not recovered from the
argument, and a *value* argument in a call-site turbofish counts as zero type
arguments, because the const-parameter mechanism landed only for `impl`-head
return types (docs/types.md: the use-site resolution step is "deliberately not
built"). So both spellings fail, in different ways.

The third spelling — widening the tail back explicitly, which docs/types.md says
is how narrowing and widening are done ("widening or narrowing is explicit") —
**fails twice over**, and the second failure is the interesting one.

*First, on a bare identifier it does not parse* — but not for the reason an
earlier draft of this file gave ("the parser stops at the comma"). The comma is
innocent. Measured, each a standalone probe:

| probe | result |
|---|---|
| `n::u8` (identifier, non-generic target) | CLEAN |
| `x::Meters` (identifier, non-generic `newtype`) | CLEAN |
| `[1, 2, 3]::List<Int, 16>` (literal receiver, generic target) | CLEAN |
| `x::Wrap<Int>` (identifier, generic target, **one** type arg, no comma) | **E0146** + E0055 + E0048 ×2 |
| `take(xs::List<Int, 16>)` (identifier, in a call argument) | E0048 |
| `fn widen(…) = xs::List<Int, 16>` (identifier, fn expression body) | E0013 |
| `let w = xs::List<Int, 16>;` (identifier, in a `let`) | E0055 + E0048 |

The split is **generic versus non-generic target type**, not commas: a
letter-led coercion on a value receiver parses a bare type name and stops. The
`E0146` on the single-argument case is the proof — "same-precedence operators do
not chain" can only fire if `<` and `>` were consumed as **comparisons**. So
`x::Wrap<Int>` is being read as `((x::Wrap) < Int) > …`. The cascade code the
author actually sees (E0048 / E0013 / E0055) is whatever the surrounding
construct hits next, which is why two readers of the same bug report different
codes.

*Second — and this is the part that survives a parser fix — the coercion does
not widen a list bound even when it parses.* Both spellings that get past the
parser still fail:

```
take((xs)::List<Int, 16>)     error[E0702]: argument has type `List<i64, 8>`,
take(xs::<List<Int, 16>>)                   parameter declared with type `List<i64, 16>`
```

The parenthesised receiver parses cleanly and the resulting expression is still
`List<Int, 8>`. So route 3 needs a parser fix **and** a widening implementation;
it is not the one-line escape it looks like.

That is the ranking: E0702 is not itself the bug. The bug is that **all three
documented ways out of it are unavailable**, so a recursive list fold — the
single most common shape in these five apps — has no spelling that typechecks.
Closing any one of the three unblocks all five apps.

### Higher-order list operations (E0728) — 2 errors

```
error[E0728]: no method `filter` on type `List<Edge, 16>`
101 |   g.edges.filter((e: Edge) => e.src == v)
error[E0728]: no method `map` on type `List<Edge, 16>`
105 |   out_edges(g, v).map((e: Edge) => e.dst)
```

`out_edges` is one `.filter` and `targets` is one `.map` — the entire reason
neither search ever touches an index. This is the LC9 row of docs/lowering.md:
*"`List::map` / `filter` / `len` become **CkLang stdlib** fns using `for` +
`CallIndirect` on the passed closure"*, behind LC8's closure lowering. No new
intrinsics and no new surface; `List.ck` written in CkLang over the `for` the
compiler already lowers.

### `.contains`, `++`, `==` on lists (E0728) — 8 errors

```
error[E0728]: no method `contains` on type `List<i64, 16>`   ×4
error[E0728]: no method `concat`   on type `List<i64, 16>`   ×4
error[E0728]: no method `equals`   on type `List<i64, 16>`   ×2
```

The same three rows `algorithms_MergeSort_trapped/trap.md` § 1 prices. `contains`
is `Equals` plus a scan; `++` is the list row of `Concat` (Prelude.ck:448 marks
it "pending its size-arithmetic fork"); `==` is the list row of `Equals`.

In this app they are load-bearing in a way worth naming: `w.found.contains(v)`
is the ONLY discovery test in the queue search, and `seen.contains(v)` is the
only one in the level search. There is no colour field, no visited bitmask and
no second `Set` — the answer list doubles as the membership structure. Restoring
`.contains` restores both searches.

### `composes Error` contributes no fields — 0 errors, and a corrected claim

**An earlier draft of this file declared a gap here that does not exist.** It
read "an error variant cannot carry its hint (E0704)" and cited
`PathErr::NoPath("no directed path joins the two nodes")`. That was an
**authoring bug, not a language gap**: `NoPath` was declared with no payload and
called with one argument, and `E0704: expected a function` is the correct
refusal. Payload-carrying variants work fine. Measured, each a standalone probe:

```
data PathErr { NoPath(String) }
fn f() -> Int or PathErr = PathErr::NoPath("no route"::String<64>)     CLEAN
data ParseErr { Bad(Int, String) }
fn f() -> Int or ParseErr = ParseErr::Bad(3, "third token"::String<64>) CLEAN
data CycleErr { Cyclic(Edge, String) }                                  CLEAN
data PathErr composes Error { NoPath }   +   PathErr::NoPath            CLEAN
match f() { n: Int -> n, PathErr::NoPath(m) -> 1 }                      CLEAN
```

So `or`-union returns, one-payload variants, two-payload variants, record
payloads, `composes Error` alongside a payload, and matching a union against
`n: Int` are **all supported today**. The app now declares `NoPath` bare and
constructs it bare, which is what docs/types.md · "Error variant shape"
prescribes anyway ("bare by default … when all they have to add is prose"), and
it is clean.

**The residue, at its true size.** One thing genuinely does not work: the
`Error` trait's contributed fields. Measured:

```
data PathErr composes Error { NoPath }
fn why(e: PathErr) -> String = e.hint

error[E0718]: no field `hint` on type `PathErr::NoPath`
```

docs/traits.md · "Trait fields" specifies that a trait body's field declarations
are "contributed … mixin-style" and read "as plain value members on the
implementing value (`v.id`, `e.hint`)", and `stdlib/Types.ck:91-96` declares
`Error` with exactly four such fields (`hint`, `site`, `stacktrace`, `cause`).
None of them exist on a value today, so `composes Error` is currently inert:
it parses, it does not fail, and it adds nothing.

That is a real (a)-class gap — the law is specified and the compiler has not
landed it — but it is a **trait-fields** gap, not an error-model gap, and it
costs this app exactly one comment where a `hint` would have gone. The
consequence worth naming is narrower than it first looks: a returned error today
carries its tag and its typed payload but has no slot for the author's
explanation, so the *meaning* half of docs/types.md's "the author supplies
meaning, the system supplies navigation" has nowhere to live yet.

**The lesson, recorded because it is the point of a trap file.** The false claim
survived a doc re-read — docs/types.md:316 really does show
`ParseErr::Empty("input was empty")` and Types.ck:92 really does say "the
non-empty trailing arg at construction" — and died in thirty seconds to a
six-line probe. Re-reading the spec confirms what the language *intends*;
only running the compiler establishes what it *refuses*. Every remaining section
of this file has now been re-checked against a standalone minimal probe.

## 2 · The FIFO question — answered, and it needs no compiler work

BFS is the algorithm that forces the question "what is a bounded queue in
CkLang?", so recording the answer here is half the point of the app.

* **`stdlib/Ring.ck` and `stdlib/Mailbox.ck` are the wrong layer.** Both are
  bounded FIFOs and both are `Region` machines: `Ring::install` is
  `Alloc::os_acquire(40 + capacity*block_size)` followed by five
  `Floor::store::<Int>` header writes (Ring.ck:63-72), and every enqueue is a
  `Floor::store` at a computed offset. Ring.ck's own header says what it is for:
  *"a receive slot is a ring of blocks; a mailbox is a ring of slots; the
  scheduler's deterministic concurrency is `concurrency × block_size` blocks in
  one ring."* That is the runtime's memory idea. An application reaching for it
  has left the language.
* **`RingBuffer<T, size>` is not in the live stdlib.** It exists at
  `tests/corpus/types/Bounded.ck:73` — a documentation module whose own header
  calls itself an exhibit of the contract layer. It is not declared in
  `tests/corpus/stdlib/Types.ck`, whose collection roster is exactly
  `String` / `List` / `Map` / `Set` (Types.ck:62-72).
* **`List<T, 16>` is the queue.** Dequeue is `[v, ..rest]`; enqueue is `++`; the
  FIFO's capacity is the list's type-level bound and so is visible in the
  signature and calculable like everything else. `drain` (Main.ck:136-140) is
  the whole loop, in five lines.

**Recommendation: add nothing.** A `Queue<T, N>` type would be a second spelling
for a bounded list consumed head-first, and CkLang's stated aesthetic is one
mechanism per concern. The only thing missing is the `Concat` / `Equals` /
`contains` impls above, which the queue shares with everything else.

## 3 · `Set<T, size>` is declared and completely empty

Related, and the reason this app uses a `List` where a set would be the textbook
choice. `stdlib/Types.ck:72` declares

```
newtype Set<T, size: Size> composes Collection<T, size>, Equals, Show
```

and that is the entire surface. Measured:

```
error[E0728]: no method `contains` on type `Set<i64, 8>`
error[E0728]: no method `add`      on type `Set<i64, 8>`
error[E0728]: no method `len`      on type `Set<i64, 8>`
error[E0301]: cannot find `new` in data type `Set`
```

There is no set literal (docs/syntax.md · "Collection literals" covers `[…]`
only), no `Set::new()`, and no operations. `Set` cannot be constructed at all
today, by any spelling — so an algorithm that wants a set uses a `List` and
accepts O(n) membership. docs/stdlib/type_collections.md lists `add` / `remove` /
`contains` under "Expected surface (sketched)" and flags the whole method
surface as "What is pending design", so this is an honest, declared gap rather
than a regression. It should be closed the same way `List` is: CkLang source
over the existing floor.

## 4 · Acceptance — what "done" looks like

When the gaps above close, this app runs and **exits 42**. Each property has its
own exit code (1..5):

| # | property | value |
|---|----------|-------|
| 1 | `bfs(g, 0)` | `[0, 1, 2, 3, 4, 5, 6, 7, 8]` |
| 2 | `distance(g, 0, 8)` | `4` |
| 3 | `distance(g, 0, 9)` | `PathErr::NoPath` |
| 4 | `distance(g, 9, 11)` | `2` |
| 5 | `bfs(g, 9)` | `[9, 10, 11]` |

The graph is `algorithms_DFS_trapped`'s, unchanged, so property 1 is directly
comparable to that app's `preorder` of `[0, 1, 3, 6, 8, 4, 2, 5, 7]` — same
graph, same start, different queue discipline, and the two lists differ from the
second element on.

## R · Re-verification against standalone probes

Every claim in this file has been re-checked with a minimal standalone program.
The probe tables live in § 1 (the three routes out of the shrinking tail) and in
the corrected § 1 error-variant section; the remaining rows:

| claim | minimal probe | result |
|---|---|---|
| `.filter` / `.map` on `List` | `xs.filter((x: Int) => x > 1)`, `xs.map(…)` | `E0728` ×2 |
| `.contains` / `.len` / `.fold` on `List` | one fn each over `List<Int, 8>` | `E0728` ×3 |
| `++` / `==` on `List` | `a ++ b`, `a == b` over `List<Int, 8>` | `E0728 concat`, `E0728 equals` |
| `Set` has no constructor | `fn b() -> Set<Int, 8> = Set::new()` | `E0301 cannot find new in data type Set` |
| `Set` has no operations | `.add`, `.contains`, `.len` on `Set<Int, 8>` | `E0728` ×3 |
| bare error variant, bare use | `data PathErr composes Error { NoPath }` + `PathErr::NoPath` | CLEAN — what this app now writes |

Ratchet: delete a section above as its slice lands, and when the file is empty,
delete `trap.md`, write `ck_driver/tests/algorithms_bfs_trapped_run.rs`, and add
the app to `RUNTIME_TESTED`.
