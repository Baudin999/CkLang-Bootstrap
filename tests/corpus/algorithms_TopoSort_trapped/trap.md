# Traps — algorithms_TopoSort_trapped

Declared gap between this app (full intended CkLang) and today's unfinished
compiler. Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`); ratchet down as the compiler grows.

**No front-end traps, in either module.** `ckc check --traps` reports the app
clean, so this file carries no `### Dfs.ckh` / `### Dfs.ck` / `### Main.ck`
blocks. That is a result in its own right — see § 1.

## 1 · The two-module split works, today, completely

This is the only multi-module app of the five and the only one whose most
interesting finding is a **non**-finding. Every one of these resolves clean:

* `Dfs.ckh` declares `Node`, `Edge`, `Graph`, `Colour`, `Walk` and three
  signatures with `///` docstrings and a mandatory `"""…"""` prose block;
  `Dfs.ck` supplies the bodies plus nine private helpers that appear nowhere in
  the header. Visibility is structural, no `pub` keyword, exactly as
  docs/modules.md · "Visibility is structural" describes.
* `Main.ck` names foreign types qualified — `Dfs::Graph`, `Dfs::Node`,
  `Dfs::Edge` — in type position, in record-literal position
  (`Dfs::Edge { src: 0, dst: 1 }`), inside a list literal's coercion
  (`[…]::List<Dfs::Node, 12>`), and as an error variant's payload type
  (`data CycleErr composes Error { Cyclic(Dfs::Edge) }`). All clean.
* `Dfs::Walk` — a record holding three lists — crosses the module boundary as a
  return value, and `w.postorder` projects off it in the caller. Clean.

`tests/corpus/README.md` warns that "today's single-file loader can't see
sibling modules, so its cross-module references resolve to nothing (E0301)".
That is stale: `tests/corpus/record_cross_module` is clean, and so is this app.
**The header/impl split is usable now, and an algorithm that wants to be a
reusable module should be written as one.**

## 2 · Typecheck — `ckc check` (12 errors)

### The shrinking tail again (E0702) — 3 errors

```
error[E0702]: argument has type `List<Edge, 11>`, parameter declared with type `List<Edge, 12>`
  --> Dfs.ck:58  [e, ..rest] -> explore(g, cross(g, w, e), rest)
error[E0702]: argument has type `List<Node, 11>`, parameter declared with type `List<Node, 12>`
  --> Dfs.ck:84  [n, ..rest] -> sweep(g, start(g, w, n.id), rest)
error[E0702]: argument has type `List<i64, 11>`, parameter declared with type `List<i64, 12>`
  --> Main.ck:89 [..init, y] -> [y] ++ reverse(init)
```

Priced in full in `algorithms_BFS_trapped/trap.md` § 1. The third instance is
worth calling out separately: it is the **init/last** pattern, not the head/tail
one, and it fails for the same reason — `[..init, y]` on a `List<Int, 12>` binds
`init : List<Int, 11>`. So both ends of the list pattern grammar are blocked by
one missing mechanism, and `reverse` — two lines, no accumulator, arguably the
prettiest function in these five apps — is one of the casualties.

### The list trait rows (E0728) — 8 errors

```
1 × no method `filter`   on `List<Edge, 12>`     Dfs.ck:17   out_edges
2 × no method `contains` on `List<i64, 12>`      Dfs.ck:22,24 colour
1 × no method `concat`   on `List<i64, 12>`      Main.ck:89   reverse
3 × no method `equals`   on `List<i64, 12>`      Main.ck      the properties
1 × no method `equals`   on `List<Edge, 12>`     Main.ck:184  the back-edge check
```

Same three rows as everywhere else: `Concat` and `Equals` are composed by `List`
(`stdlib/Types.ck:70`) with no impl written, and `filter` / `contains` are the
LC9 row of docs/lowering.md.

`colour` is the one worth naming. Deriving a node's colour from two
`contains` probes instead of storing a colour field is what makes it impossible
for the colour to disagree with the orders — the whole correctness argument of
the walk rests on those two calls, and they are the two that do not compile.

### An error variant cannot carry its hint (E0701) — 1 error

```
error[E0701]: expected 1 argument, found 2
  --> Main.ck:101
101 |     [e, ..rest] -> CycleErr::Cyclic(e,
102 |       "this edge points back at a node still on the walk's current path, …")
```

The payload-variant twin of the E0704 `algorithms_BFS_trapped/trap.md` § 1
records for a bare variant. `CycleErr::Cyclic(Dfs::Edge)` declares one field;
supplying the `hint` as the trailing argument — which docs/types.md · "Errors
are data" and `stdlib/Types.ck:92` both specify — is counted as a second
positional payload.

Note how much the error is costing here specifically. types.md · "Error variant
shape" says structured data goes in the payload and prose goes in the `hint`,
and this variant is the textbook case: the `Edge` is what the caller reports on,
the sentence explaining what a back edge means is prose. Today you can have one
or the other.

## 3 · A record literal cannot stand in a `match` scrutinee

Not a trap (the source is written around it) but a real parser finding.

```
match e == Dfs::Edge { src: 2, dst: 0 } {
```

produces, measured:

```
error[E0303]: expected a value, but `Edge` is a type
error[E0062]: expected `}` to close match body
error[E0063]: expected `->` in match arm     ×2
error[E0019]: expected type                  ×2
error[E0013]: unexpected token at top level
```

— six cascading errors from one ambiguity: the `{` after `Dfs::Edge` is read as
the match body's opening brace. docs/syntax.md notes that `match` uses "the same
Pratt-termination property" for its scrutinee that `for` uses for its iterable,
which is exactly this rule; the consequence for record literals is not written
down anywhere.

The app writes `let closing = Dfs::Edge { src: 2, dst: 0 };` one line earlier
and matches on `e == closing`, which is arguably better code. But the diagnostic
is the problem, not the workaround: **E0303 "expected a value, but `Edge` is a
type" is actively misleading.** `Dfs::Edge` *is* being used as a value
constructor and that is legal everywhere else in this same file (`dag()` builds
eight of them). An agent reading E0303 would go and look for a missing
constructor, or start doubting the cross-module path — the two things that are
in fact fine. The message that would have saved the trip is
`a record literal in a match scrutinee is ambiguous with the match body; bind it
to a name first, or parenthesise it`.

## 4 · Acceptance — what "done" looks like

When the gaps above close, this app runs and **exits 42**. Each property has its
own exit code (1..5):

| # | property | value |
|---|----------|-------|
| 1 | `topo(dag())` | `[6, 0, 2, 5, 1, 3, 4]` |
| 2 | `Dfs::walk(dag()).postorder` | `[4, 3, 1, 5, 2, 0, 6]` |
| 3 | `Dfs::walk(dag()).preorder` | `[0, 1, 3, 4, 2, 5, 6]` |
| 4 | `Dfs::walk(dag()).back` | `[]` |
| 5 | `topo(cyclic())` | `CycleErr::Cyclic(Edge { src: 2, dst: 0 })` |

Properties 2 and 3 together are the discriminating pair: an implementation that
reversed the *discovery* order instead of the *finish* order would return
`[6, 5, 2, 4, 3, 1, 0]`, which puts 5 before 2 and violates `2 → 5`. Only
postorder is sound, and the app asserts both lists so the difference is visible
in the failure, not just in the verdict.

Ratchet: delete a section above as its slice lands, and when the file is empty,
delete `trap.md`, write `ck_driver/tests/algorithms_toposort_trapped_run.rs`,
and add the app to `RUNTIME_TESTED`.
