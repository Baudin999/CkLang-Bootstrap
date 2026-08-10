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

## 2 · Typecheck — `ckc check` (11 errors)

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
1 × no method `equals`   on `List<Edge, 12>`     Main.ck      the back-edge check
```

Same three rows as everywhere else: `Concat` and `Equals` are composed by `List`
(`stdlib/Types.ck:70`) with no impl written, and `filter` / `contains` are the
LC9 row of docs/lowering.md.

`colour` is the one worth naming. Deriving a node's colour from two
`contains` probes instead of storing a colour field is what makes it impossible
for the colour to disagree with the orders — the whole correctness argument of
the walk rests on those two calls, and they are the two that do not compile.

### `composes Error` contributes no fields — 0 errors, and a corrected claim

**An earlier draft of this file declared a gap here that does not exist.** It
read "an error variant cannot carry its hint (E0701)" and cited
`CycleErr::Cyclic(e, "…")`. That was an **authoring bug, not a language gap**:
`Cyclic` declares one payload field and was called with two arguments, and
`E0701: expected 1 argument, found 2` is the correct refusal. Verified
standalone, this is clean:

```
record Edge composes Equals, Show { src: Int, dst: Int }
data CycleErr composes Error { Cyclic(Edge) }
fn topo() -> Int or CycleErr = CycleErr::Cyclic(Edge { src: 2, dst: 0 })
fn main() -> Int =
  match topo() { n: Int -> n, CycleErr::Cyclic(e) -> e.src }
```

— `composes Error` beside a record payload, construction, and destructuring the
payload out of the union in a `match` arm, all supported. The app now
constructs `CycleErr::Cyclic(e)` and is clean.

**The residue, at its true size:** the `Error` trait contributes no fields.
`e.hint` on a `composes Error` value is `E0718: no field hint`
(measured; priced in full in `algorithms_BFS_trapped/trap.md` § 1). So the
`Edge` payload — the part docs/types.md · "Error variant shape" says should be
a payload — works, and the prose half that should ride in `hint` has nowhere to
go. For this variant that is the better half surviving: "which dependency is
circular?" is the question a caller actually computes with.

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

## R · Re-verification against standalone probes

Every claim in this file has been re-checked with a **minimal standalone
program** rather than inferred from this app's own diagnostics — the discipline
this app's own corrected § 1 exists to enforce. Confirmed standalone:

| claim | result |
|---|---|
| shrinking cons tail | `E0702 List<i64,7>` vs `List<i64,8>` |
| shrinking init/last tail (`[..init, y]`) | `E0702 List<i64,7>` vs `List<i64,8>` |
| generic-in-the-bound route | `E0706` ×2 + `E0708` ×2 |
| explicit widening, bare identifier + generic target | parse failure, code varies by context |
| explicit widening, parenthesised or `::<…>` | parses, still `E0702` — does not widen |
| `.filter` / `.map` / `.contains` / `.len` / `.fold` on `List` | `E0728` ×5 |
| `++` and `==` on `List` | `E0728 concat`, `E0728 equals` |
| `Set` has no constructor and no operations | `E0301 new`, `E0728` ×2 |
| payload variants, two-payload variants, `composes Error` + payload, union `match` | **CLEAN** — the corrected § 1 |
| `composes Error` contributes `hint` | `E0718 no field hint` |

Ratchet: delete a section above as its slice lands, and when the file is empty,
delete `trap.md`, write `ck_driver/tests/algorithms_toposort_trapped_run.rs`,
and add the app to `RUNTIME_TESTED`.
