# Traps — algorithms_Dijkstra_trapped

Declared gap between this app (full intended CkLang) and today's unfinished
compiler. Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`); ratchet down as the compiler grows.

This is the only one of the five algorithm apps with a **front-end** trap, and
that one trap is worth the whole file: there is no way to construct an empty
`Map`.

### Main.ck

```trap
E0301: 179, 60
```

## 1 · `Map` cannot be constructed (E0301) — the declared trap

```
error[E0301]: cannot find `new` in data type `Map`
   --> Main.ck:179:60
179 |   settle(g, Search { settled: []::List<Int, 8>, dist: Map::new().set(src, 0) })
    |                                                            ^^^ E0301
```

`Map::new()` is the spelling the docs use — docs/effects.md:21
(`files: Map<Path, Bytes> = Map::new()`), docs/meta-substrate.md:43
(`subscribers: Map<EventKind, List<ActorId<_>>> = Map::new()`),
docs/stdlib/type_collections.md:19 (`Construction: List::new()`, …). It does not
resolve, and neither does `Set::new()`. There is no map literal either:
docs/syntax.md · "Collection literals" defines `[e1, e2, …]` for lists and
nothing else, so `Map<K, V, N>` is a type with **no inhabitant expressible in
source**. `List` escapes this only because the empty-list literal
`[]::List<T, N>` exists.

This is the smallest, highest-leverage gap in the five apps: it is a resolution
error, so it stops the pipeline, and it stops it in a program whose whole point
is the keyed table.

## 2 · One resolution error hides seventeen (the diagnostics finding)

`ckc check` on this app prints **exactly one error**. With the trap worked
around in a scratch copy — `Map::new()` replaced by a stub returning
`Map<Int, Int, 8>` — the same app prints **seventeen**:

```
7 x E0728  no method `get`    on type `Map<i64, i64, 8>`
2 x E0728  no method `set`    on type `Map<i64, i64, 8>`
1 x E0728  no method `keys`   on type `Map<i64, i64, 8>`
2 x E0728  no method `equals` on type `List<i64, 8>`
4 x E0702  argument has type `List<_, m>`, parameter declared `List<_, n>`
1 x E0706  cannot determine type argument `T` for `Option::Some`
```

(Re-measured 2026-08-18, same method: `Map::new()` replaced by a recursive stub
of the right type. Still seventeen, not the same seventeen — the previous
revision's `1 x E0728 no method filter on type List<Arc, 16>` is **gone**,
`filter` resolves, and the bound arithmetic behind it surfaces as a fourth
E0702 instead.)

Resolution errors cut typecheck off entirely. For a human that is a mild
annoyance; for the AI-first error model it is the difference between one
round-trip and eighteen, because an agent fixing the reported error learns
nothing about the sixteen behind it. The other four apps in this family have no
resolution errors and so report their full typecheck set in one pass — which is
exactly why they read as a useful work list and this one does not.

Worth stating plainly: the *stopping* is defensible (a name that does not
resolve has no type, so downstream results would be noise). What is not
defensible is that the output gives no signal that seventeen further problems
are queued behind it. `note: type checking was skipped because resolution
failed` would cost one line and change the agent's plan.

## 3 · `Map` has no operations either (E0728) — 10 errors

(Unchanged at 10 by the 2026-08-18 re-measurement: no `Map` row has landed.)

```
error[E0728]: no method `get` on type `Map<i64, i64, 8>`    (×7)
  --> Main.ck:137  match s.dist.get(v) {
error[E0728]: no method `set` on type `Map<i64, i64, 8>`    (×2)
error[E0728]: no method `keys` on type `Map<i64, i64, 8>`   (×1)
```

docs/stdlib/type_collections.md lists `get` / `set` / `remove` / `contains` /
`keys` / `values` / `entries` under **"Expected surface (sketched)"** and puts
"Full method surfaces for all four" under **"What is pending design"**. So this
is honest declared debt, not a regression — but it means the deepest collection
in the language has zero live operations, and any program that needs a keyed
table today cannot be written at all.

Two sub-decisions inside it are still open and this app had to pick one of each:

* **The lookup return shape.** type_collections.md says `get(k)` returns
  "`V or NotFound` (exact name and shape pending — likely a `Map`-specific
  sentinel rather than a stdlib `Option`, consistent with the no-`Option`-wrapper
  rule)". This app writes `Option<V>`, and the argument for it is
  docs/types.md · "Generics": the no-wrapper rule is about **errors** ("There is
  no `Option`, `Result`, or `Either` wrapper … error variants go in the return
  union directly"), and `stdlib/Types.ck:76` says `Option` is "the ordinary
  'maybe a value', never an error envelope". **A missing key is an absence, not
  a failure**, which is precisely `Option`'s job. A `Map`-specific `NotFound`
  sentinel would make every map lookup carry an error-shaped value the caller
  must distinguish from real errors. **Open question for the owner; the app
  states its choice rather than assuming it is settled.**

* **Iteration order.** type_collections.md: "Iteration order: pending. Likely
  insertion-order for predictability". This app's property 3 —
  `settled == [0, 1, 2, 5, 4, 3]` — is only well-defined because `frontier`
  reads `dist.keys()` and `cheapest` keeps the FIRST strict minimum. The graph's
  weights were chosen so no two frontier nodes ever tie, so the answer does not
  actually depend on key order; but a program that *did* tie would have an
  answer that depends on an undecided stdlib decision, and would not know it.
  **Locking insertion-order would make that class of program deterministic.**

## 4 · `Option` has no combinators — the sharpest verbosity finding

Not a compiler error at all; the code typechecks in shape. But `closer` is what
"compare two map lookups" costs today:

```
fn closer(s: Search, v: Int, best: Option<Int>) -> Bool =
  match best {
    Option::None -> true,
    Option::Some(b) -> match s.dist.get(v) {
      Option::None -> false,
      Option::Some(cv) -> match s.dist.get(b) {
        Option::None -> true,
        Option::Some(cb) -> cv < cb
      }
    }
  }
```

Eleven lines and three levels of nesting to say `cost(v) < cost(b)`. What it
wants to be is one line:

```
fn closer(s: Search, v: Int, best: Option<Int>) -> Bool =
  Option::is_none(best) || Option::lt_by(s.dist.get(v), s.dist.get(best), 0)
```

— or, with the two combinators every language with `Option` eventually grows:

```
fn closer(s: Search, v: Int, best: Option<Int>) -> Bool =
  match best {
    Option::None -> true,
    Option::Some(b) -> Option::or_else(s.dist.get(v), 0) < Option::or_else(s.dist.get(b), 0)
  }
```

This is category (b): **missing stdlib, writable in CkLang today, needing no
compiler work.** `Option<T>` is declared at `stdlib/Types.ck:80` with no module
beside it. A short `Option.ck` — `or_else`, `is_some`, `is_none`, `map`, `zip` —
is pure `match` over an existing `data` and would collapse this function and the
three like it in this file (`improves`, `settled_cost`, and the `cheapest` fold)
to one line each. Nothing about it touches the floor, the type system, or a
locked decision.

The counter-argument deserves a hearing: CkLang deliberately refuses
combinator-heavy surfaces elsewhere (no `?` operator, no `Result`), on the
grounds that explicit `match` is more legible to an AI reader. That argument
holds for **error propagation**, where the point is that every failure path is
visible. It does not hold here: nothing is being hidden by `or_else`, and the
three-deep pyramid actively obscures that the function is a single comparison.

## 5 · `Option::Some(v)` needs a turbofish (E0706)

```
error[E0706]: cannot determine type argument `T` for `Option::Some`
  --> Main.ck:129
129 |     [v, ..rest] when closer(s, v, best) -> cheapest(s, rest, Option::Some(v)),
```

`v` is bound by a pattern on a `List<Int, 8>`, so it is manifestly `Int` and the
variant's `T` is manifestly `Int`. Synthesis-only inference is supposed to make
exactly this work — a construct produces its own complete type bottom-up
(docs/impl/type-system/inference.md, cited from docs/syntax.md). The payload's
type is not flowing into the variant's type argument.

The documented workaround is the universal pin, `Option::Some::<Int>(v)`, which
is correct but is the turbofish doing a job inference already has the
information for. Low severity, high frequency: every `Some` construction in
every program pays it.

## 6 · The priority queue is a fold, and that is the right answer

Recorded because it is the design question the app was built to ask, and the
answer is "change nothing".

Dijkstra is usually taught with a binary heap. A heap is an **array plus index
arithmetic** — `2i + 1`, `(i - 1) / 2`, sift-up, sift-down — and index
arithmetic is the exact shape these apps exist to avoid. `cheapest`
(Main.ck:126-131) is the priority discipline stated as what it is: "the
tentative node with the smallest known distance", one fold, three arms.

On a graph bounded `List<Int, 8>` that is also the faster program. And the
bound is not incidental: because every collection carries its maximum in the
type, the compiler *knows* the frontier is at most 8 wide, so the O(n) scan has
a calculable worst case and the heap's asymptotic advantage has no room to
appear. A language where the bound is invisible cannot make that trade
legible — this one puts it in the signature.

If a `List<Int, 4096>` graph ever needs the heap, the honest CkLang answer is a
`Heap<T, N>` **type** in the stdlib with `push` / `pop_min`, written in CkLang,
not index arithmetic inlined into the algorithm.

## 7 · Acceptance — what "done" looks like

When the gaps above close, this app runs and **exits 42**. Each property has its
own exit code (1..5):

| # | property | value |
|---|----------|-------|
| 1 | `dijkstra(g, 0).dist.get(4)` | `Option::Some(20)` |
| 2 | `dijkstra(g, 0).dist.get(3)` | `Option::Some(21)` |
| 3 | `dijkstra(g, 0).settled` | `[0, 1, 2, 5, 4, 3]` |
| 4 | `dijkstra(g, 0).dist.get(6)` | `Option::None` |
| 5 | `dijkstra(g, 4).settled` | `[4]` |

Property 3 is the discriminating one: 4 settles before 3 although 4 is further
from the source in hops. A BFS-shaped bug that ordered by structure rather than
by cost passes 1, 2, 4 and 5 and fails only 3.

## R · Re-verification against standalone probes

Every claim in this file has been re-checked with a **minimal standalone
program** — the smallest source that exercises just that construct — rather than
inferred from this app's own diagnostics. That discipline exists because one
earlier claim in this family (`algorithms_BFS_trapped`, "an error variant cannot
carry its hint") turned out to be an authoring bug in the app, not a gap in the
language: the app declared a payload-free variant and called it with an
argument. It survived a documentation re-read and died to a six-line probe.

Confirmed standalone for this app:

| claim | minimal probe | result |
|---|---|---|
| `Map` / `Set` have no constructor | `fn a() -> Map<Int,Int,8> = Map::new()` | `E0301 cannot find new in data type Map` (and `Set`) |
| `Map` / `Set` have no operations | `.get` `.set` `.keys` on `Map<Int,Int,8>`; `.add` `.contains` on `Set<Int,8>` | `E0728` ×5, one per method |
| `Option::Some(v)` cannot infer `T` | `fn f(v: Int) -> Option<Int> = Option::Some(v)` | `E0706 cannot determine type argument T` |
| the pin fixes it | `Option::Some::<Int>(v)` | CLEAN |
| one resolution error masks the rest | this app with `Map::new()` stubbed out | 1 error becomes 17 |

Not re-probed, because it is not a diagnostic: the `Option` combinator finding
(§ 4) is a verbosity observation about code that typechecks in shape, and the
`Map` iteration-order and lookup-return-shape questions (§ 3) are quotations
from docs/stdlib/type_collections.md's own "pending design" list.

Ratchet: delete a section above as its slice lands (starting with the `### Main.ck`
block the moment `Map` becomes constructible), and when the file is empty,
delete `trap.md`, write `ck_driver/tests/algorithms_dijkstra_trapped_run.rs`,
and add the app to `RUNTIME_TESTED`.
