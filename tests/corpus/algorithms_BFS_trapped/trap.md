# Traps — algorithms_BFS_trapped

Declared gap between this app (full intended CkLang) and today's unfinished
compiler. Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`); ratchet down as the compiler grows.

**No front-end traps.** `ckc check --traps` reports the app clean, so this file
carries no `### Main.ck` block. Everything below is typecheck and beyond.

## 1 · Typecheck — `ckc check` (16 errors)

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

— and that is exactly what `algorithms_DFS_trapped/trap.md` § 1 measured as
**E0706 + E0708**: inference is synthesis-only so `n` is not recovered from the
argument, and a *value* argument in a call-site turbofish counts as zero type
arguments, because the const-parameter mechanism landed only for `impl`-head
return types (docs/types.md: the use-site resolution step is "deliberately not
built"). So both spellings fail, in different ways.

The third spelling — widening the tail back explicitly, which docs/types.md says
is how narrowing and widening are done ("widening or narrowing is explicit") —
**does not parse**. Measured on a reduced probe:

```
fn widen(xs: List<Int, 8>) -> List<Int, 16> = xs::List<Int, 16>
error[E0013]: unexpected token at top level (expected a declaration keyword)
   |                                                           ^ E0013   (the `,`)
```

The coercion turbofish `x::List<T, N>` parses after a **list literal**
(`[1, 2, 3]::List<Int, 16>` is used throughout these apps and is clean) but not
after an **identifier**: the parser stops at the comma inside the generic
arguments. docs/syntax.md · "the universal turbofish" describes one rule —
"`x::T` — starting with a letter, naming the whole target type — is coercion" —
with no carve-out for the receiver being a name rather than a literal.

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

### An error variant cannot carry its hint (E0704) — 1 error

```
error[E0704]: expected a function, found `PathErr::NoPath`
  --> Main.ck:193
193 |       [] -> PathErr::NoPath("no directed path joins the two nodes"),
```

docs/types.md · "Errors are data" specifies `hint` as *"the trailing argument at
the construction site"* and shows the exact form this app writes
(`ParseErr::Empty("input was empty")`, docs/types.md:317). `stdlib/Types.ck:92`
repeats it: `hint: String  // required — the non-empty trailing arg at construction`.

The compiler implements neither shape. Measured on a reduced probe:

| written | result |
|---|---|
| `PathErr::NoPath("hint")` | `E0704: expected a function, found PathErr::NoPath` |
| `PathErr::NoPath` | clean |
| `ParseErr::Bad(3, "hint")` | `E0701: expected 1 argument, found 2` |
| `ParseErr::Bad(3)` | clean |

So a returned error today can carry its payload but **not its hint** — and the
`hint` is the field the whole AI-first error story rests on (docs/types.md: "the
author supplies *meaning* (`hint`); the system supplies *navigation*"). Note
that the *raise* lane has a working spelling — `Panic::raise(payload, hint)`,
used throughout `stdlib/Ring.ck` — so it is specifically the returned lane that
has no way to say why.

E0704's message is also the least helpful in the set: "expected a function" is
what the resolver concluded, not what the author did wrong. It should say that
`NoPath` is a bare variant, that the extra argument looks like a `hint`, and
that variant-with-hint construction is not yet built.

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

Ratchet: delete a section above as its slice lands, and when the file is empty,
delete `trap.md`, write `ck_driver/tests/algorithms_bfs_trapped_run.rs`, and add
the app to `RUNTIME_TESTED`.
