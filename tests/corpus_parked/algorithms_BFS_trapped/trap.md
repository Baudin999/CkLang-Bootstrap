# Traps — algorithms_BFS_trapped

Declared gap between this app (full intended CkLang) and today's unfinished
compiler. Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`); ratchet down as the compiler grows.

**No front-end traps.** `ckc check --traps` reports the app clean, so this file
carries no `### Main.ck` block. Everything below is typecheck and beyond.

## 1 · Typecheck — `ckc sizes` (13 errors, re-measured 2026-08-18)

```
E0702 x9   argument has type `List<T, m>`, parameter declared with type `List<T, n>`
E0723 x2   unhandled variant `List<i64, 32>` / `List<i64, 18>` in a `List or List` union
E0728 x2   no method `equals` on type `List<i64, 16>`   (Main.ck:279:19, 285:39)
```

### What CLOSED since this file was last written

The previous revision declared 15 errors in three groups, and two of the three
are **gone**:

| declared then | today |
|---|---|
| `.filter` / `.map` on `List` — E0728 x2 | resolve; the LC9 row landed |
| `.contains` x4, `concat` x4 — E0728 x8 | resolve |
| `equals` x2 — E0728 | still E0728, and now the ONLY missing list row |

So the whole "Higher-order list operations" section and most of the
"`.contains`, `++`, `==`" section were describing a compiler that no longer
exists. `w.found.contains(v)` and `seen.contains(v)` — the only discovery tests
in either search — work, which is exactly the "restoring `.contains` restores
both searches" this file predicted.

### The shrinking tail, and now the growing one (E0702) — 9 errors

`[v, ..rest]` on a `List<T, 16>` binds `rest : List<T, 15>`, and `xs ++ [v]`
widens to `List<T, 18>` / `List<T, 32>`. Both are correct — the bound is part of
the type's identity and widening or narrowing is explicit (types.md ·
"Collections carry a maximum size") — and neither fits the fold's own
`List<T, 16>` parameter. The count went 5 → 9 because `++` now type-checks: the
concat that used to stop at E0728 reaches the argument check instead.

**Every fold in every one of these apps is a recursion over a shrinking list,
and today none of them can be written.** The three documented ways out are all
unavailable, and that ranking is unchanged:

1. **Be generic in the bound** — `fn offer<n: Size>(w: Wave, pending: List<Edge, n>)`.
   Measured in `algorithms_DFS_trapped/trap.md` §1: **E0708 x2** (a *value*
   argument in a call-site turbofish counts as zero type arguments, because the
   const-parameter mechanism landed only for `impl`-head return types).
2. **Widen the tail back explicitly.** Two failures, and the second survives a
   parser fix. *First*, on a bare identifier it does not parse — the split is
   **generic versus non-generic target type**, not commas. Measured, each a
   standalone probe:

   | probe | result |
   |---|---|
   | `n::u8` (identifier, non-generic target) | CLEAN |
   | `x::Meters` (identifier, non-generic `newtype`) | CLEAN |
   | `[1, 2, 3]::List<Int, 16>` (literal receiver, generic target) | CLEAN |
   | `x::Wrap<Int>` (identifier, generic target, **one** type arg, no comma) | **E0146** + E0055 + E0048 x2 |
   | `take(xs::List<Int, 16>)` (identifier, in a call argument) | E0048 |
   | `fn widen(…) = xs::List<Int, 16>` (identifier, fn expression body) | E0013 |
   | `let w = xs::List<Int, 16>;` (identifier, in a `let`) | E0055 + E0048 |

   The `E0146` on the single-argument case is the proof — "same-precedence
   operators do not chain" can only fire if `<` and `>` were consumed as
   **comparisons**, so `x::Wrap<Int>` is read as `((x::Wrap) < Int) > …`. The
   cascade the author sees (E0048 / E0013 / E0055) is whatever the surrounding
   construct hits next, which is why two readers of the same bug report
   different codes.
   *Second*, the coercion does not widen a list bound even when it parses:
   `take((xs)::List<Int, 16>)` and `take(xs::<List<Int, 16>>)` both still give
   `E0702: argument has type List<i64, 8>, parameter declared with type
   List<i64, 16>`.
3. **Infer the bound from the argument** — not built.

Closing any one of the three unblocks all five apps.

### A widened list meets its declared return as a union (E0723) — 2 errors

```
E0723  unhandled variant `List<i64, 32>` in `List<i64, 16> or List<i64, 32>`
E0723  unhandled variant `List<i64, 18>` in `List<i64, 16> or List<i64, 18>`
```

New since the last revision, and a direct consequence of `++` landing: a fn
declared to return `List<T, 16>` whose body can produce `List<T, 18>` gets an
`or`-union of the two bounds rather than a bound mismatch, and the union is then
unhandled. Same root cause as the E0702 rows — two bounds of one list type are
two distinct types — surfacing at the return instead of at an argument.

### `equals` is the last missing list row (E0728) — 2 errors

`==` on a list is the `Equals` row, and it is the only list method the app calls
that has no impl. `List` composes `Equals` in `stdlib/Types.ck:93`; a `composes`
clause with no matching impl is accepted in silence, so the refusal only appears
at the call site.

### `composes Error` contributes no fields — 0 errors, and a corrected claim

**An earlier draft of this file declared a gap here that does not exist.** It
read "an error variant cannot carry its hint (E0704)" and cited
`PathErr::NoPath("no directed path joins the two nodes")`. That was an
**authoring bug, not a language gap**: `NoPath` was declared with no payload and
called with one argument, and `E0704: expected a function` is the correct
refusal. Payload-carrying variants work fine. Measured, each a standalone probe:

```ck
data PathErr { NoPath(String) }
fn f() -> Int or PathErr = PathErr::NoPath("no route"::String<64>)     CLEAN
data ParseErr { Bad(Int, String) }
fn f() -> Int or ParseErr = ParseErr::Bad(3, "third token"::String<64>) CLEAN
data CycleErr { Cyclic(Edge, String) }                                  CLEAN
data PathErr composes Error { NoPath }   +   PathErr::NoPath            CLEAN
match f() { n: Int -> n, PathErr::NoPath(m) -> 1 }                      CLEAN
```

**The residue, at its true size.** One thing genuinely does not work: the
`Error` trait's contributed fields. Measured:

```ck
data PathErr composes Error { NoPath }
fn why(e: PathErr) -> String = e.hint

error[E0718]: no field `hint` on type `PathErr::NoPath`
```

traits.md · "Trait fields" specifies that a trait body's field declarations are
"contributed … mixin-style" and read "as plain value members on the implementing
value (`v.id`, `e.hint`)", and `stdlib/Types.ck` declares `Error` with such
fields. None of them exist on a value today, so `composes Error` is currently
inert: it parses, it does not fail, and it adds nothing. That is a real
**trait-fields** gap, not an error-model gap, and it costs this app exactly one
comment where a `hint` would have gone. It shows up as a live diagnostic in
`calc` and `todo_effect`, which read a `hint` across a module boundary; this app
does not read one, so it contributes 0 errors here.

**The lesson, recorded because it is the point of a trap file.** The false claim
survived a doc re-read and died in thirty seconds to a six-line probe.
Re-reading the spec confirms what the language *intends*; only running the
compiler establishes what it *refuses*. The same lesson applies to this file's
own numbers: the 15-error inventory above was true when written and had drifted
to 13 different errors by the time anyone re-ran it, because the corpus harness
reconciles RESOLUTION only and nothing machine-checks a trap file's typecheck
prose.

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

Every claim in this file has been re-checked with a minimal standalone program;
the whole-app inventory in § 1 was re-measured on 2026-08-18 with `ckc sizes`.
The probe tables live in § 1 (the three routes out of the shrinking tail) and in
the corrected § 1 error-variant section; the remaining rows:

| claim | minimal probe | result |
|---|---|---|
| `.filter` / `.map` / `.contains` / `.len` on `List` | one fn each over `List<Int, 8>` | CLEAN (2026-08-18) |
| `.fold` on `List` | `xs.fold(0, (acc: Int, x: Int) => acc + x)` | `E0728 fold` |
| `++` / `==` on `List` | `a ++ b`, `a == b` over `List<Int, 8>` | `++` CLEAN, `E0728 equals` |
| `Set` has no constructor | `fn b() -> Set<Int, 8> = Set::new()` | `E0301 cannot find new in data type Set` |
| `Set` has no operations | `.add`, `.contains`, `.len` on `Set<Int, 8>` | `E0728` ×3 |
| bare error variant, bare use | `data PathErr composes Error { NoPath }` + `PathErr::NoPath` | CLEAN — what this app now writes |

Ratchet: delete a section above as its slice lands, and when the file is empty,
delete `trap.md`, write `ck_driver/tests/algorithms_bfs_trapped_run.rs`, and add
the app to `RUNTIME_TESTED`.
